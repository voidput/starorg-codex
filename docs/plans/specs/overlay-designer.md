---
title: "2.2 overlay designer: whole stream overlays, built like cockpits"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# 2.2 overlay designer: whole stream overlays, built like cockpits

Owner ask (2026-12-25): "lets also plan a designer for the obs overlays to use the same features"
(the Designer's, and drafting over MCP).

Tracking issue: [#160](https://github.com/voidput/starorg-codex/issues/160).

Release: 2.2 (owner's split, [2.1, 2.2 and 2.3](v2-2-v2-3-roadmap.md)); planned as 2.1 at first.

Builds on the [panel designer](v2-panel-designer.md) (section 7), the
[stream overlay](obs-overlay.md) and [designs over MCP](mcp-cockpit-designs.md).

**Built 2026-12-25** (branch `feat/overlay-designer`): steps 1 to 6 and the guides. Left, all by hand:
a stream in OBS on Windows and Linux, the app's window, and long runs. See [what is
built](#what-is-built).

## Today

| | Preset overlays | Panel overlays (2.0) |
|---|---|---|
| What | A fixed list of widgets | One panel of yours |
| Per Browser Source | One overlay | One panel, eight sources at most |
| Look | Its own options | A look or theme |
| Page logic, several parts, placing | No | No |

A streamer who wants a speed bar, a shield ring and a mission card adds three sources and lines
them up in OBS by hand.

## What the player gets

Designer > **Overlays**: a canvas the size of the stream (1920 x 1080 to start with, or 2560 x 1440,
3840 x 2160, 1080 x 1920 upright, or typed). Drag panels anywhere on it, pick a theme, press
**Add to OBS**. One Browser Source shows all of it.

## Decisions

1. **An overlay design is a kind of its own** beside panels, looks and cockpit designs. It uses the
   same panels, looks, themes, rules, editor parts, undo and save flow. The canvas is what is new.
2. **Placed freely, not on the cockpit's page grid.** Positions are parts of the canvas width and
   height, so a design made at 1080p fits at 1440p. Snapping to edges, centre, other parts
   and a safe margin.
3. **See-through by default.** The editor shows a checkerboard, or a picture the player picks
   from their PC to line things up. That picture stays in memory and is never saved or served.
4. **Rust decides what is served**, as for panel overlays: the design rebuilt by allowlist, only the
   signals it reads, visibility and page logic worked out in Rust, buttons as lamps, no route
   that presses anything.
5. **Privacy defaults stay.** Identity signals never; CrimeStat off, one switch per overlay design.
6. **Presets and panel overlays keep working** at their addresses. Nothing is converted. **Make a
   design from this** on a panel overlay starts one from it.

## Features shared with cockpits

| Cockpit feature | On an overlay |
|---|---|
| Panels, instruments, looks, themes, maker colours | The same |
| Page logic ("When ... show ...") | The same, up to 8 pages; no page keys |
| Show and hide by rule | The same, with none, fade or slide (0.2 s; off for reduced motion) |
| Alert in words | As a part to place |
| Game.log events | No part of their own: a panel with a readout of the last event |
| Ready-made designs | Yes, see below |
| Share file, code, packs | Yes, a new kind; import rules as today |
| Drafts over MCP | Yes, the same tools with kind `overlay` |
| Buttons, page keys, holds | No: a button draws as its lamp |
| Shapes and arrangements | No: a canvas size, and **Copy for another size** |

## Ready-made overlays

Flight strip, Combat corners, Quantum banner, Mining, Mission tracker, and Quiet (only shows
something when there is something to show). All follow a theme.

## Sound

One switch per overlay design, as on the presets. Only one overlay should play alerts: the editor
says so when another source already does.

## Limits

12 parts a page, 8 pages, 8 overlay designs. Values at most four times a second, as today. A budget
test holds the page's size to the panel overlay's; CPU use and long runs in OBS are checked by hand.

## Build order

1. The document kind: parser in TypeScript, projection in Rust, shared fixtures, hostile input tests.
2. The page and its stream (`/d/<slot>`), Add to OBS for it.
3. The canvas editor: place, size, snap, order, theme, preview with sample values.
4. Page logic, show and hide, effects.
5. Ready-made overlays, sharing, packs.
6. Kind `overlay` in the MCP tools and the draft card.
7. Guides, privacy page, and a real stream test in OBS on Windows and Linux.

It comes after the draft tools of [designs over MCP](mcp-cockpit-designs.md) (their step 3), so
both kinds use one draft folder and one card.

## Open questions, answered with the recommendation (2026-12-25, for the owner to confirm)

1. Pictures of the player's own (a logo)? **Not in this release**: files would be a new thing to serve and share.
2. A click-through window over the game itself? **Not here**: a step of its own, [the window over the game](nav-game-overlay.md#the-window-over-the-game). See [what a second host needs](#what-a-second-host-needs).

Settled while building, where the text above left room:

| Question | Choice |
|---|---|
| Where a design is kept | In the layouts file, `overlay_designs`, by its place `overlay-1` to `overlay-8`; the place is its id and the end of its address |
| Effect of a new part | Fade |
| CrimeStat and sound on an import, a pack or a draft | Always off; a file never carries them. Replace keeps what the player had |
| Which alerts | As a new preset overlay: Warning and up, no location. No filter of its own yet |
| Alerts in words | One part a page |
| A part whose rule cannot be read | Left out, not shown always |
| A pack's panel or look in a design | Copied into the player's own when it is saved, so the server reads only those |
| Size of a new part | 50 px a page cell on a canvas 1080 px on its shorter side; the look's type grows with the canvas, up to 2.2 times |
| When the connection breaks | Values go at once; after one failed reconnect nothing is drawn |

## What a second host needs

The window over the game should show the same designs. Checked 2026-12-25; nothing of it is built.

**Free of OBS already.** The document names no host. Reading it, what a page is told, page logic and
which parts show are pure Rust (`designer/overlay_design.rs`). The page is a plain web page with an event
stream; any browser view on this PC can open `/d/<slot>`. Its stream comes in through `StreamDeps`, so
another transport fits `openDesignStream`.

**Tied to the stream overlay today:**

| What | Where | What the window needs |
|---|---|---|
| Served only while the **Stream overlay** switch is on | `overlay.rs` `sync` | A reason of its own to listen, or its own transport |
| The page takes its design from its address | `DesignOverlayApp.svelte` (`location.pathname`) | The slot and the stream handed in, if it does not load the address |
| Drawn at the canvas's exact pixels, from the upper left | `.dov` in `DesignOverlayApp.svelte` | A scale to the game's window: other resolutions, screen scaling |
| CrimeStat and sound are one switch per design, for every host | `crime_stat`, `sound` | A choice per host. With sound on, two hosts play each alert twice, and the editor's warning does not know of it |
| Sound starts by itself, which OBS allows | `unlock()` on the page | The window's autoplay setting |
| Four pages a design, eight in all, shared with OBS | `STREAMS_PER_ID`, `MAX_STREAMS` | A place kept for the window |
| Every open page counts as an OBS page in the status and for **Test alert** | `overlay.rs` `status`, `alert_pages` | To be counted apart |
| One page state per design | `Follow` by slot in `overlay/designs.rs` | Nothing: both hosts show the same page |

Which designs the window shows, and its show/hide key, are settings of the window, not of the design.

## What is built

- **Document**: `app/src/lib/designer/overlayDesigns.ts` and `app/src-tauri/src/designer/overlay_design.rs`,
  held together by `fixtures/overlay-design.json`.
- **Server and page**: `app/src-tauri/src/overlay/designs.rs` (`/d/<slot>`), `app/design-overlay.html`,
  `app/src/DesignOverlayApp.svelte`. Add to OBS takes a design as it takes a preset.
- **Editor**: Designer > Overlays (`OverlaysTab.svelte`, `OverlayEditor.svelte`, `OverlayCanvas.svelte`).
- **Game.log events**: no part of their own; a panel of yours with a readout of the last Game.log event.
- **Ready-made**: the six named above, `app/src/lib/designer/builtins/overlays.ts`.
- **Sharing**: Share kind `overlay`, pack kind `overlay` (folder `overlays/`).
- **Assistant**: kind `overlay` in the six design tools, the draft card and the pictures; `design_guide`
  has the topic `overlays`.

Tests: `overlaydesigns`, `designoverlaypage`, `overlaybuiltins`, `overlayuse`, `designerdrafts` and
`designguide` in `app/tests`; `overlay::designs_tests`, `designer::overlay_design` and the pack tests in the
app crate; `crates/starorg-mcp/tests/designs.rs`.
