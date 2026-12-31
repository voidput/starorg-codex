---
title: "2.2 overlay designer: whole stream overlays, built like cockpits"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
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
3840 x 2160, 1080 x 1920 upright, one of the player's monitors, or typed, up to 7680 each way). Drag panels anywhere on it, pick a theme, press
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
7. **A part has a size of its own** (`scale`, 0.4 to 3, absent or 1: as before; added 2026-12-26).
   Its panel's type, bars, icons and gaps are drawn that much larger on top of the canvas's type
   size (`overlayScale`); names never under 9.5 px and figures never under 9 px of the canvas, the
   floors a panel already has, so 40 % is the smallest size and a small part's names stop shrinking
   there. A **corner** drag scales the part: box and `scale` by one factor, the box's shape and the
   opposite corner kept, the factor taken along the diagonal, snapping on the nearer axis. A **side**
   drag, Shift on a corner, the pixel fields and Shift with arrows size the box alone, as before,
   and the panel lays itself out again in it. The **Size** stepper (Build on screen's inspector, 5 % a press)
   and the **Size (%)** field (the editor) set it around the part's middle. Each change is one step
   to undo. Chosen over a box-only corner drag because a panel's labels and gaps are fixed in px:
   a smaller box squeezed them instead of shrinking the panel. Rust reads it as TypeScript does
   (`fixtures/overlay-design.json`, "a part's own size") and sends it to the page only when it is
   not 1; an older build drops the field and draws the part at 1 in its box. The overlay-wide Size
   of the game overlay (`fit.rs`'s `k`) scales the whole canvas on top, so the two multiply; `fit.rs`
   places boxes only and did not change.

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

Flight strip, Combat corners, Quantum banner, Mining, Mission tracker, Navigation, and Quiet (only
shows something when there is something to show). All follow a theme.

For the game overlay: Visor, Dogfight, Turret, On foot and All round. Every part of them has **No box**,
and none stands within a tenth of the canvas width of the middle. Lower third is for a stream.

## No box

`"bare": true` on a panel part: no plate, frame or title; the text gets an outline in the look's plate
colour. Anything but `true` is dropped, and so is the field on the alerts in words. An older version
drops it when it saves the design, and the panel has its box again.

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
2. A click-through window over the game itself? **Not here**: a step of its own, [the game overlay](game-overlay.md). See [what a second host needs](#what-a-second-host-needs).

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
| Size of a new part | 50 px a page cell on a canvas 1080 px on its shorter side; the look's type grows with the canvas, up to 4 times (8K) |
| When the connection breaks | Values go at once; after one failed reconnect nothing is drawn |

## What a second host needs

The window over the game shows the same designs: [the game overlay](game-overlay.md) (#179). Its
window is built; the rest is planned there. What this spec's code gives it and what it changes:

**Free of OBS already.** The document names no host. Reading it, what a page is told, page logic and
which parts show are pure Rust (`designer/overlay_design.rs`). The stream comes in through
`StreamDeps` and `designPage`, so another transport fits.

| Tied to the stream overlay | Where | The game overlay's answer |
|---|---|---|
| Served only while the **Stream overlay** switch is on | `overlay.rs` `sync` | Its own transport (Tauri events), its own switch |
| The page takes its design from its address | `DesignOverlayApp.svelte` | A page of its own; the drawing becomes one component for both |
| Drawn at the canvas's exact pixels, from the upper left | `.dov` | Places and one scale worked out in Rust, sent as `place` |
| CrimeStat and sound are one switch per design | `crime_stat`, `sound` | CrimeStat is the window's own setting; no sound there at all |
| Team parts are in no design | `read`, `serve` | `serve` takes them when the host says so; only that window does |
| Four pages a design, eight in all; every page counts as an OBS page | `STREAMS_PER_ID`, `MAX_STREAMS`, `status` | Not a page of the server: not counted |
| The per-page step lives in the server's pump | `overlay/designs.rs` `pump` | Moved into one type both hosts call |
| One page state per design | `Follow` by slot | Each host keeps its own |

Which design the window shows, and how it is shown and hidden, are settings of the window, not of
the design.

## Parts list

(2026-12-26.) The editor's Parts column and Build on screen's parts drawer share
`app/src/lib/designer/partList.ts`: the rows in groups made of where each panel comes from
(`panelOffers`' `from`): **Alerts** (what is no panel) first, then **Your panels**, then the
built-in groups (`PANEL_GROUPS`' labels, their order) and one group a pack. A row's sub-line keeps
only what its heading does not say (the alerts' "cards, only while an alert shows"). The search
folds case and accents and needs every word in the name, the group or the old sub-line.

Since 2.3 the column (`OverlayPartsList.svelte`) also serves the cockpit editor, and a player can group
it by where a part is from (the start here), by what it shows (`panelTopic.ts`) or not at all, and
sort it by name or size (`partList.ts` `viewParts`; remembered per place by `partView.svelte.ts`). The
cockpit editor and Designer > Panels have filters too. Build on screen's drawer keeps the groups by
where from, and shares the folded groups with this column.

- Editor (`OverlayPartsList.svelte`): headings are buttons with `aria-expanded`, a chevron and the
  count; folded groups in localStorage `starorg:overlay-parts-folded`, all open at first. While a
  search runs every group with a hit shows open and nothing is folded or unfolded; no hit: "No part
  matches" and **Clear search**. Heading and search stay in view while the column scrolls. Tab order
  only (the list has no roving focus).
- Over the game (Build on screen's drawer, `ArrangeDrawer.svelte`): the same headings, counts and
  folding (the same localStorage key, so a group folded in one is folded in the other), the search
  only where keys reach the window, focused when the drawer opens. Esc with text clears it; empty,
  it closes what is open, then ends building (`ArrangeLayer.svelte`). It is that window's one text
  field. A row is clicked to add, or dragged onto the screen.

### Parts that need something

(2026-12-26.) A part that cannot work now is not offered: it is left out of the rows before they
are grouped, so the search does not find it, the counts do not count it and a group with nothing
left is gone. `app/src/lib/designer/partConditions.ts` holds it in one table, `NEED_TABLE`: each need
names the element kinds that need it and its words. A panel needs what any element of any of its
arrangements needs (`panelNeeds`, nested stacks too, so a panel of your own or a pack's counts as
well); a ready-made overlay what its panels need (`overlayNeeds`).

| Need | Kinds | Met while | Foot line of the Parts list |
|---|---|---|---|
| `relay` | `party`, `squad`, `fleet`, `target`, `help` (`TEAM_KINDS`): the built-in Team group | the relay is in this build and its plugin is on, **and** the connection is in a room (`publisher.state` `connected`, sharing or only seeing the team) | "Party parts appear while you are in a relay room." |
| `navigation` | `nav_strip`, `nav_radar`: Heading strip, Way to a place, Planet radar; the ready-made **Navigation** | the Navigation plugin is on (or the plugin list cannot be read); not its "Show my position over the game" switch, which the parts show as "Position is hidden" | "Navigation parts appear when Navigation is on." |

- **Only offering.** Parts already on an overlay are never removed or changed: they draw, and can be
  moved, duplicated and removed as ever. Opening a ready-made one by its link is not gated either.
- **Foot.** One quiet line per unmet need that hides a row, under the Parts list, the drawer and the
  two lists of ready-made overlays (Designer > Overlays, Settings' Game overlay card).
- **Live.** The app window reads the relay's status and the Plugins list from their stores
  (`stores/partNeeds.svelte.ts` over `relay.svelte.ts` and `plugins.svelte.ts`, which follow the
  `relay` and `plugins` events). Build on screen's kit carries each row's `needs` and the `facts` at
  the start (`arrangeKit`); the overlay's window then follows the same two events itself
  (`factsFromPlugins`, `factsFromRelay`: the connection only, never the teammates). It may listen to
  every app event and call no other command for this.
- **Every part where nothing is live.** A kit without `facts` (the browser mock's samples, an older
  kit) offers every part (`ALL_MET`); `&unmet` in the mock offers none of them. Previews, pictures and
  the assistant's design guide are not gated.

## What is built

- **Document**: `app/src/lib/designer/overlayDesigns.ts` and `app/src-tauri/src/designer/overlay_design.rs`,
  held together by `fixtures/overlay-design.json`.
- **Server and page**: `app/src-tauri/src/overlay/designs.rs` (`/d/<slot>`), `app/design-overlay.html`,
  `app/src/DesignOverlayApp.svelte`. Add to OBS takes a design as it takes a preset.
- **Editor**: Designer > Overlays (`OverlaysTab.svelte`, `OverlayEditor.svelte`, `OverlayCanvas.svelte`).
- **Cockpit guides** (2026-12-29): `CockpitPicker.svelte` over the canvas picks one of 20 ships;
  `app/src/lib/designer/cockpitZones.ts` (pure, zones and math from Stay On Target, MIT) places the ship's
  instruments on the canvas for the player's field of view, `OverlayCanvas.svelte` draws them, also in Build
  on screen (`cockpit` in the kit). They are in window memory (`stores/cockpitGuide.svelte.ts`): never in a design,
  the drawn overlay or OBS. `game_overlay_fov` gives the field of view (vertical degrees) and nothing else of the
  game's `attributes.xml`; without one the player types it.
- **Game.log events**: no part of their own; a panel of yours with a readout of the last Game.log event.
- **Ready-made**: the six named above, `app/src/lib/designer/builtins/overlays.ts`.
- **Sharing**: Share kind `overlay`, pack kind `overlay` (folder `overlays/`).
- **Assistant**: kind `overlay` in the six design tools, the draft card and the pictures; `design_guide`
  has the topic `overlays`.

Tests: `overlaydesigns`, `cockpitzones`, `designoverlaypage`, `overlaybuiltins`, `overlayuse`, `designerdrafts` and
`designguide` in `app/tests`; `overlay::designs_tests`, `designer::overlay_design` and the pack tests in the
app crate; `crates/starorg-mcp/tests/designs.rs`.
