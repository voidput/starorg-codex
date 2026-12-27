---
title: Radial wheel element and wheel pack
tags: [docs, plans, specs]
status: done
updated: 2026-12-27
---

# Radial wheel element and wheel pack

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.1 (owner, 2026-12-25: "we will send it in 2.1").

## What the player gets

A new designer element **Wheel**: 2 to 12 keys, each a sector of one ring around a hub, the first at the
top and then clockwise, each one action (same picker as the button element) with an icon and a
short label. Tap a key to press it; the hub names the wheel and says what the pointed, focused or last pressed key is (or how many are lit). Ships as a built-in content pack with two
panels: **Emote wheel** (the stateless emote actions in the action map) and **Ship wheel**
(lights, doors, landing gear, quantum, scan, and the like, with their action states shown on
the slice as on a button).

## Decisions

| Question | Decision |
|---|---|
| New element or a layout of buttons | New element kind `wheel` in `lib/designer/panel.ts`, slices are the selector's `Choice` (label, action, icon, optional `when` that lights it). Each key is the shared `ControlKey`, so the press gate, dangerous-action dialog and display-command guard are the button's. Arrow keys, Home and End go round. |
| Key shape | A sector of the ring (redesign 2026-12-27, owner: "the wheel looks bad"): the keys tile the ring with an even gap, set in the look's well, corners soft, cut or square as the look's. Face (icon, name, state word) upright in the largest rectangle every sector holds, one size for all keys. A 44 px circle must fit inside each key (along its middle; a half ring's centroid sits by the hub). Hub 33 to 40 % of the radius by key count. 9 to 12 keys that all have icons may leave the names to the hub (state word ON). |
| Small form | Where the ring has no 44 px or no room for the names: the keys **unrolled**, a grid of flat ring segments (upright sides, a shallow outer arc on top), same faces and edges, in ring and keyboard order, under a header that says what the hub would. Picked over a half wheel (fits wide-low tiles only) and two rings (inner keys too small). |
| States | Lit: the key's fill, a bright edge on the outer arc, the look's glow. Off: recessed in the well. Stateless: raised. Not known: hatched, dashed edge. On its way: stripes round the outer arc. Asks first or danger: its tone round the inner arc, "!" and "Asks first" as on a flat key. Hold and cooldown rings in the face. Press sinks the key toward the hub (transform only). |
| Centre | Not a control. The wheel's name, then the pointed / focused / last pressed key's name and state (fades in, `--panel-slow`), else the count of lit keys. A centre action or page switch: later, if asked. |
| Stream overlay | Shown like a selector (`panel_overlay.rs`): the lit slice as a phase; no action is served. |
| Press rules | Same as `button`: player-initiated only (threat model T8, T9), dangerous actions open the confirm dialog, display windows call only their own commands. |
| State | A slice whose action has a state shows it like a button does; stateless (emotes) show none. |
| Hold-to-open (press a key, wheel shows, release on a slice) | Not in 2.2: needs a global key hook. Touch and mouse only. |
| Pack | Built-in content pack (`v2-content-packs`), so it is editable and shareable as usual. |

## How it is built (2026-12-25, on `dev`)

| Piece | Where |
|---|---|
| Geometry (sector paths per corner, face room, touch circle, ring or unrolled), hit test, arrow keys | `app/src/lib/designer/wheel.ts` |
| Schema (2-12 slices, dangerous slices dropped on import), actions, signals | `app/src/lib/designer/panel.ts` (`WheelEl`, `MIN_SLICES`, `MAX_SLICES`) |
| Renderer | `components/designer/elements/ControlsElement.svelte`, `controls.css` (`.cp-wheel*`) |
| Editor | `lib/designer/editor.ts` (palette, label, size, template), `InstrumentFields.svelte` (slice list) |
| Touch check (a key's touch circle as drawn, against 44 px) | `lib/designer/shapes.ts` |
| Overlay projection | `app/src-tauri/src/designer/panel_overlay.rs` |
| Pack: Emote wheel, Ship wheel (operator modes, lights, gear, shields; lit by state) | `lib/designer/builtins/panels/wheels.ts` |
| Tests | `app/tests/designerwheel.test.ts`, kind count in `designerpanel.test.ts`, a wheel on the look sample page; `scripts/render-motion.cjs --only wheel` films point, press and a key lighting |

Seen in the browser mock's Designer preview (Emote wheel). Owner: press slices on the real
display window and the LAN view; hold-to-open stays out (needs a global key hook).

## Open

- Which emotes go in the default wheel: the 8 of the existing Emotes panel for now (owner may pick others from the action map).
