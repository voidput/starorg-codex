---
title: "StarOrg Instrument Design Language: overlays and MFD craft"
tags: [docs, plans, specs]
status: active
updated: 2026-12-30
---

# StarOrg Instrument Design Language: overlays and MFD craft

A unified visual and interaction language for StarOrg Codex's four live surfaces: **Game overlay**,
**OBS stream overlay**, **Second-screen touch MFDs** (Corsair Xeneon Edge, tablets, phones), and
**1:1 hardware bezel MFDs** (Moza AMPCD, Thrustmaster Cougar, WinWing MIP).

Built directly on `local/2.2`'s look token system (`--look-*`), WCAG 2.2 AA contrast validation
(`checkLook`), Ship Maker auto-theming (`maker-theme.md`), and low-cost motion grammar
(`ui-ux-redesign.md` 3.4) with zero CIG art and zero idle loops over the game.

## 1. Five design laws

1. **Luma carries sharpness; hue carries meaning.** Active bar tips, center-zero ticks, dial needle
   spines, and alert badges anchor on high luminance contrast (`--cp-hot-core`) so instruments hold
   up over both bright planetary glare and YUV 4:2:0 video compression.
2. **Recessed wells, not floating boxes.** Every panel derives a zero-blur 4-step optical stack
   purely from its look tokens (`--look-bg`, `--look-surface`, `--cp-well`, `--cp-raised`) plus a
   subtle 1 px top specular highlight and linear sheen — no compositor `backdrop-filter` blur.
3. **Pre-attentive geometry first, numbers second.** Leading-edge 2.5 px hot-core bar caps,
   bipolar center-zero modes (`bipolar: true` on `bar` and `gauge`), dual-ring calibration arcs
   with tip pips, double-envelope shield warnings, and radar forward FOV wedges read in under
   200 ms peripherally.
4. **Quiet cruise, loud crisis.** Nominal flight stays calm; caution (`warn`) and critical
   (`danger`) escalate through both geometry (4 px severity rails, static diagonal hazard tabs,
   solid high-contrast pills) and bounded finite emphasis.
5. **Zero-cost tactility and honest motion.** The `keycap` button variant adds a recessed socket,
   raised beveled face, integrated top LED status strip, and 1 px press travel (`44 px+` touch
   targets). All motion obeys `--panel-*` and drops to `0 ms` under `prefers-reduced-motion` and
   performance mode.

## 2. What ships in this pass

- **Derived optical depth (`customPanel.css`, `instruments.css`, `overlay.css`):**
  - `--cp-well`, `--cp-raised`, `--cp-hot-core` derived via `color-mix()` from `--look-*` (zero
    hardcoded hex colors in panel CSS).
  - 3 px header accent lead notch on titled inside-frame panels; top inner specular highlight and
    sheen on plates; recessed wells with internal quarter-ticks on bars and upright levels.
  - Broadcast-safe `>= 2 px` colored brackets, top sheen, 4 px left severity rail, and static
    diagonal hazard corner tab on critical stream alert cards (`overlay.css`).
- **Tactile `keycap` button variant (`look.ts`, `controls.css`):**
  - Fourth `VARIANTS.button` option (`'keycap'`) with recessed socket, specular cap, top LED status
    bar (solid on, dashed hatch when unknown, diagonal hazard band when guarded/danger), and 1 px
    press travel.
- **Upgraded SVG instrumentation and bipolar modes:**
  - `BarEl` and `GaugeEl` gain `bipolar?: boolean` (TS `panel.ts`, Rust `panel_overlay.rs`, MCP
    `guide.gen.json`, and `ElementInspector.svelte`) for center-zero bars and top-centered roll/trim
    arcs.
  - `GaugeElement`: outer dashed calibration hair-ring, active tip pip, bipolar center datum tick.
  - `DialElement`: recessed circular well, two-tone needle (accent blade + hot-core spine), ringed
    center hub cap.
  - `ShieldElement` and `ShipElement`: double-envelope inner dashed danger wash on low/down faces
    and sharper StarOrg geometric silhouette.
  - `NavRadarElement`: 60° forward FOV cone (`headingUp`) and subtle N/E/S/W crosshair axes.
  - `CompassElement` and `TapeElement`: chamfered lubber-line heading pill and raised avionics
    caret value frame.
  - `BodyElement`: chamfered geometric tactical silhouette with centerline and chestplate detail,
    keeping the exact 6 injury hit-zones and tier pills.
  - `BigGauge`: recessed bar track with 2 px bright leading-edge highlight.
- **Built-in flagships:**
  - Look `starorg-instrument` (`StarOrg Instrument`): void plates `#0b1220`, cut corners, cyan
    hairlines + soft edge glow, Orbitron caps + Inter figures, `button: 'keycap'`.
  - Screen design `builtin-design-tactical-mfd` (`Tactical MFD`): instrument-first cockpit layout
    built for square/desk bezel MFDs and wide touch strips in `StarOrg Instrument`.
- **Authoring and live Build-on-Screen UX:**
  - `LookEditor`: 5-state live preview switcher (`Cruise`, `Combat (warnings & low)`, `Quantum`,
    `On foot`, `Stale link`).
  - `OverlayEditor` and `OverlayCard`: dark-space and bright/dark split-luminance backdrop options
    alongside the transparency checkerboard (`OverlayBackdrop.css`).
  - `ArrangeBar` / `ArrangeLayer` (Build on screen): inline Look / Ship maker switcher directly in
    the live toolbar with full undo/redo history.

## 3. Ten instrument styles (2.3)

- `lib/designer/instrumentStyle.ts` draws a scale "from here to there" in a style: the track is 0..1, a
  level 0..v, a caution zone the part it covers. Gauge, dial, shield, ship, rings and compass use it;
  bars are cut to the same form in `instrumentStyle.css`. A level above empty always lights a mark.
- `variants.instrument` on a look (absent: `classic`), `hints.instrument` on a design and `instrument` on
  an overlay (over any look: `inInstrument`).
- Speed and altitude walls: a tall `tape` stands up in every look, its marks on the outer edge (mirrored at
  the left of a panel), its value the largest text. Panels `builtin-speed-wall`, `builtin-altitude-wall`,
  `builtin-speed-altitude-walls`.
- Quiet cruise: healthy shield faces in `--cp-calm`, switches that are on tinted, faultless lamps muted;
  danger lamps solid with black or white ink, whichever reads better (`--look-on-danger`).
- Open: caution against accent under colour blindness (Phosphor, MISC, Banu, Drake), and the maker frames
  `maker-theme.md` describes but nothing draws yet.

## 4. Next phase (future follow-up)

- Live flight-input visualizer elements (`stick_pad` 2D XY grid, `strafe_pad`, `keycap_cluster`)
  once live HID/axis input streaming is exposed to the overlay bridge.
- Dedicated `1:1` bezel-softkey screen shape aligning perimeter OSB labels to physical Cougar /
  Moza / WinWing buttons.
