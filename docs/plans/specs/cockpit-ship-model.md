---
title: "Cockpit: the current ship in 3D"
tags: [docs, plans, specs]
status: active
updated: 2026-12-21
---

# Cockpit: the current ship in 3D

A **Ship model** card at the end of the Live telemetry page's in-ship cockpit: the ship you are
in, as the Explorer's Model tab draws it (the Print shell: geometry only, no materials). Off by
default; the game may be running, so it costs nothing until it is opened.

## Behaviour

- **Where.** Inside `Cockpit.svelte`, after the systems row of the in-ship body, in the page
  layout only (not the telemetry display's strip). Where the cockpit is mounted does not change.
- **Which ship.** `shipModelWhat(frame class_name, context ship)` in `app/src/lib/shipmodel.ts`:
  the frame's `vehicle.state.class_name` first (the ship you are in now), else the debounced
  game context's ship; the entity id the game appends (`_` and 6+ digits) is dropped. A value
  must look like a class (`MANU_Model[_Variant]`, letters, digits, underscores, at most 96
  characters), else the ship is **unknown**: the card says so and loads nothing.
- **Which record.** The asset worker finds an entity by that short name (`find_record`:
  entities first), so no GUID lookup is needed. A name with no record, or a record that is not
  an entity, reads *No model for this ship in this channel's game files.* Models need
  Developer mode, as in the Explorer; with it off the card says where to turn it on.
- **Which channel.** The streaming channel (its files hold this build's ship), else the
  selected one.
- **Open state.** Closed by default; open or closed is kept in `localStorage`
  (`starorg.cockpit.shipModel.open`, "1" / "0").
- **Loading.** Nothing loads while closed: the view (`ShipModelView.svelte`) and three.js are a
  separate chunk imported the first time the card opens. If that import fails (a fetch error, a
  dev-server reload), it is not kept: the card offers **Try again**, and the next open retries
  too (`retryingOnce`). The view mounts only while open and is keyed on channel and ship
  (`shipModelViewKey`), so closing the card or a new ship unmounts it, which disposes the
  scene (geometry, material, renderer, WebGL context) and cancels an export still running
  (`exportGuard`: the job is cancelled on unmount, or as soon as it is reported if that comes
  after the unmount; a view closed before the export starts starts none).
- **Detail.** Any step the Explorer's slider offers that is already in the asset cache (and not
  too large for the viewer) shows at once, the lightest such step first (`shipModelPlan`), so a
  higher detail exported in the Explorer is reused. With nothing cached, the lightest step:
  a **Load model** button (the export runs once in
  its own process under the memory limit; *Not much memory is free now* when the backend says
  so, then **Load anyway** after `needs-decision`); nothing when the step is over the limit or
  too large for the viewer.
- **Motion.** The model turns slowly (one turn in 40 s) while it is shown, the page is visible
  and the view is on screen; dragging holds it; a **Rotate** toggle switches it off. With
  `prefers-reduced-motion: reduce` it never turns and the toggle is not shown. The loop
  (`startSpin`) stops at once when it should not turn.
- **Accessibility.** The header button is the toggle (`aria-expanded`; `aria-controls` only
  while the body exists); the section is named *Ship model*. The view is an image named
  *3D model of* the ship's friendly name. Orbit and zoom are pointer only (a hint in the
  tooltip); **Reset view** is a button.
- **Cost.** The renderer's pixel ratio is capped at 1.5 (`cappedPixelRatio`). `ModelScene`
  draws only on change; the rotation's animation-frame loop runs only while it turns, so a
  hidden page, a view scrolled away or a closed card draws nothing.

## Code

- `app/src/lib/shipmodel.ts`: mapping, plan, problem texts, pixel-ratio cap, rotation rules
  (tests: `app/tests/shipmodel.test.ts`), plus the lazy-import retry, the export guard, the
  load-failure texts, the view key and the spin loop.
- `app/src/components/telemetry/ShipModelCard.svelte` (the fold) and `ShipModelView.svelte`
  (the lazy view).
- `app/src/lib/modelscene.ts`: an optional `maxPixelRatio` and `spin(rad)`; the Explorer is
  unchanged (cap 2, no spin).
- Mock: `&ship=SYN_Ship_003` sets the stream's ship class to a mock record with a model.
  Renders: `app/scripts/render-cockpit-model.cjs` (closed, open, open with motion and the
  Rotate toggle on and off, no model; dark and light).

## Open

- Owner: open the card in a ship on a real install (cached and first export) and check the
  class names the game sends map to the right entity for a few ships (variants, ground
  vehicles).
