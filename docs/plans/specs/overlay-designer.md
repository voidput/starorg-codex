---
title: "2.1 overlay designer: whole stream overlays, built like cockpits"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# 2.1 overlay designer: whole stream overlays, built like cockpits

Owner ask (2026-12-25): "lets also plan a designer for the obs overlays to use the same features"
(the Designer's, and drafting over MCP).

Tracking issue: [#160](https://github.com/voidput/starorg-codex/issues/160).

Builds on the [panel designer](v2-panel-designer.md) (section 7), the
[stream overlay](obs-overlay.md) and [designs over MCP](mcp-cockpit-designs.md).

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

## Decisions (proposed)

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
| Alert in words, Game.log events | As a part to place |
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
test holds the page to the presets' CPU use; long runs in OBS are checked by hand.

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

## Open questions (recommended answer first)

1. Pictures of the player's own (a logo)? Not in 2.1: files would be a new thing to serve and share.
2. A click-through window over the game itself? Not in 2.1.
