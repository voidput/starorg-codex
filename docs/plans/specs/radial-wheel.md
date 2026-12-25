---
title: Radial wheel element and wheel pack
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Radial wheel element and wheel pack

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.1 (owner, 2026-12-25: "we will send it in 2.1").

## What the player gets

A new designer element **Wheel**: 2 to 12 round keys on a ring around a hub, the first at the
top and then clockwise, each one action (same picker as the button element) with an icon and a
short label. Tap a key to press it; the hub shows the wheel's name. Ships as a built-in content pack with two
panels: **Emote wheel** (the stateless emote actions in the action map) and **Ship wheel**
(lights, doors, landing gear, quantum, scan, and the like, with their action states shown on
the slice as on a button).

## Decisions

| Question | Decision |
|---|---|
| New element or a layout of buttons | New element kind `wheel` in `lib/designer/panel.ts`, slices are the selector's `Choice` (label, action, icon, optional `when` that lights it). Each key is the shared `ControlKey`, so the press gate, dangerous-action dialog and display-command guard are the button's. Arrow keys, Home and End go round. |
| Key shape | Round: on a ring circles fit closer than squares (12 slices at a 240 px wheel: 37 px round, 26 px square). |
| Centre | The wheel's name only. A centre action or page switch: later, if asked. |
| Stream overlay | Shown like a selector (`panel_overlay.rs`): the lit slice as a phase; no action is served. |
| Press rules | Same as `button`: player-initiated only (threat model T8, T9), dangerous actions open the confirm dialog, display windows call only their own commands. |
| State | A slice whose action has a state shows it like a button does; stateless (emotes) show none. |
| Hold-to-open (press a key, wheel shows, release on a slice) | Not in 2.2: needs a global key hook. Touch and mouse only. |
| Pack | Built-in content pack (`v2-content-packs`), so it is editable and shareable as usual. |

## How it is built (2026-12-25, on `dev`)

| Piece | Where |
|---|---|
| Layout, hit test, arrow keys | `app/src/lib/designer/wheel.ts` |
| Schema (2-12 slices, dangerous slices dropped on import), actions, signals | `app/src/lib/designer/panel.ts` (`WheelEl`, `MIN_SLICES`, `MAX_SLICES`) |
| Renderer | `components/designer/elements/ControlsElement.svelte`, `controls.css` (`.cp-wheel*`) |
| Editor | `lib/designer/editor.ts` (palette, label, size, template), `InstrumentFields.svelte` (slice list) |
| Touch check (a key, not the whole wheel, against 44 px) | `lib/designer/shapes.ts` |
| Overlay projection | `app/src-tauri/src/designer/panel_overlay.rs` |
| Pack: Emote wheel, Ship wheel (operator modes, lights, gear, shields; lit by state) | `lib/designer/builtins/panels/wheels.ts` |
| Tests | `app/tests/designerwheel.test.ts`, kind count in `designerpanel.test.ts`, a wheel on the look sample page |

Seen in the browser mock's Designer preview (Emote wheel). Owner: press slices on the real
display window and the LAN view; hold-to-open stays out (needs a global key hook).

## Open

- Which emotes go in the default wheel: the 8 of the existing Emotes panel for now (owner may pick others from the action map).
