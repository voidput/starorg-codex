---
title: "Ship maker theme"
tags: [docs, plans, specs]
status: active
updated: 2026-12-21
---

# Ship maker theme

With **Settings > Look and window > Appearance > Ship maker** on **Auto: ship maker**, the app
takes the look of the ship you sit in: its maker's HUD colour as the accent, and the maker's
border style on the cockpit's cards and gauges. Owner ask (2026-12-21): "we need it to theme
based on the ship if you have it set to a auto mode", with the reference sheet "Maker border
styles, v2" (left: each maker's own in-game HUD; right: the widgets Left / Center (Roll,
Throttle) / Right, glass then projection).

**Credit:** the colours, shapes and weights were pulled from the game by **AdobeWan AVS**. The
user guide and Footer > About > Credits name them too.

## Scope

- The telemetry display window, the Live telemetry page (the Cockpit), LAN view's paired page
  (phone or tablet), and the whole app's accent.
- Colour and border style (shape, weight, Drake's amber glass). No background pictures.
- Default: off (**Default**: the accent picked above it). Remembered with the other Appearance
  settings (`appearance.maker_accent` in `app.json`; older files read as `default`).

## Values

| Maker | Border (`data-maker-border`) | Weight | Colour | Notes |
|---|---|---|---|---|
| Aegis | `rail` | 1px | `#6EDFF3` | thick side follows position: left widget thick left, right widget thick right, center bottom rail |
| Anvil | `brackets` | 1.5px | `#5FFAEE` | |
| Drake | `brackets-dots` | 2.5px | `#E59A3C` | amber glass `#C47412` at 30% |
| Esperia | `round` | 2px | `#FC7057` | |
| Gatac | `hex-top` | 1px | `#776EFF` | hexagon with a full top bar |
| Kruger | `rounded` | 2px | `#95FDDC` | all sides |
| Mirai | `slant` | 1px | `#3AC2EE` | left, center or right by position |
| Origin | `round` | 1px | `#92C7FB` | |
| RSI | `notched` | 2px | `#C3E4FF` | left and right |
| MISC | `round` | 3px | `#F1D256` | |

Every other ship (Crusader, Argo, Aopoa, Banu, Consolidated Outland, Tumbril, Greycat, an
unknown prefix), on foot and no ship: the normal app theme.

## Behaviour

- **Which maker.** `makerOfClass` in `app/src/lib/makerTheme.ts`: the ship class's prefix, the
  game's manufacturer codes (`AEGS_`, `ANVL_`, `DRAK_`, `ESPR_`, `GAMA_`, `KRIG_`, `MRAI_`,
  `ORIG_`, `RSI_`, `MISC_`; the same table as `starorg_core::fleet::MAKERS`), case-insensitive.
  The telemetry pages load no game data, so there is no manufacturer record to prefer; every
  class carries the prefix. The ship is the frame's `vehicle.state.class_name`, else the game
  context's ship while seated (pilot, gunner, crew).
- **Hysteresis.** The last ship's maker stays while you are on foot, in EVA, in a station or
  between seats, until a different ship is entered (another styled maker switches; a ship
  without a style goes back to the normal theme). So the colours do not flash on every exit. It
  ends with the stream: no frame, or a new stream session (`nextKept` tracks the store's
  `telemetry.session`, because on a new session the store clears and sets the frame inside one
  event, so the frame alone never looks absent).
- **Auto applies only while telemetry knows a ship**: with Live telemetry off or stopped, the
  normal theme shows.
- **Accent.** `--primary` (and through it the ring, the sidebar's primary, the glows) becomes
  the maker's colour. Dark keeps the HUD colour (each of the ten reads at 4.5:1 or better on the
  dark surfaces; `darkAccent` would lighten one that did not). Light: the HUD colours are made
  for a dark canopy and several are pale on white (RSI `#C3E4FF` is 1.3:1), so `lightAccent`
  lowers the HSL lightness (same hue and saturation, 1% steps) until it reads at 4.5:1 on white
  and the page background (`#EEF2F7`): RSI becomes `#006EC8`, MISC `#846C0B`, Drake `#9C6015`. Text on a filled accent is near-black or white, whichever reads
  better. Tested for every maker in `app/tests/makertheme.test.ts`. The frame lines use the HUD
  colour on dark and the derived one on light.
- **Frames.** `app/src/styles/maker-borders.css`: an element with `maker-frame` draws the
  maker's border in a `::after` overlay (borders and gradients; `clip-path` for Gatac and Mirai
  on the inner frames), position-aware through `data-maker-pos="left|center|right"` on the
  element (none reads as center). The Cockpit card is center, the Flight group left, the ship
  gauges center, the pilot gauges right (on foot: Health left, Oxygen center, the side block
  right). The element's own 1px border stays for the layout, transparent. The shapes, as the
  sheet's Left / Center / Right widgets draw them:
  - Aegis `rail`: thin full-height sides with short tips at the top corners, no top line; the
    bottom is a thin line with a thick (3x) segment: Left the left 60% plus a short thick
    upright at the bottom-left corner, Center the middle half, Right the mirror of Left.
  - Gatac `hex-top`: a hexagon (points left and right) and, above it with a 3px gap, a separate
    bar three times the weight, as wide as the flat top. Diagonals are at most 40px tall
    (20px on the card), with straight sides between on taller frames. The frame's content
    moves down and in to clear the lines.
  - Mirai `slant`: Left cuts both left corners, Right both right corners, Center all four. The
    cut is 16px wide and min(30%, 16px) tall, so a short widget gets about a third.
  - RSI `notched`: a faint (30%) 1px rounded outline, and bright full-height brackets left and
    right whose top and bottom ends angle inward at the corners.
- **The outer card** (`maker-card`) keeps its fill: no `clip-path` on it, and the round
  brackets' vertical radius is capped (`18px / min(40%, 24px)`) so a tall card keeps a corner.
  Only lines are drawn on it.
- **LOW.** A gauge under its threshold (`data-low`) sets the frame colour `--c` to
  `--destructive`: the red outline survives in the maker's shape, with the LOW tag.
- **Drake glass.** A 30% `#C47412` tint over the card background, on outer cards only
  (`maker-card`: the Cockpit card), for Drake only. The tint moves the card's colour (white
  becomes `#EDD5B8`, the void card `#453323`), and the app's text colours fell under 4.5:1 on
  it (light: muted 4.43, success 4.02, warning 3.97, destructive 4.43, the Drake accent 3.61;
  dark: destructive 3.86). `glassInk` (`lib/makerTheme.ts`) moves each text token of the theme
  (`INK`, mirrored from app.css and tested against it) and the accent by HSL lightness (darker
  on light, lighter on dark) until it reads at 4.5:1 on the tinted card and the plain one;
  maker-borders.css sets them on the glass card only (`data-maker-glass`). Tokens that read
  already are unchanged.
- **Reduced motion.** The frames fade their background colour over 0.3 s only under
  `prefers-reduced-motion: no-preference` and only while a styled maker is on; otherwise they
  change at once. Auto without a styled ship changes nothing, motion included.
- **Root attributes.** `lib/makerThemeApply.svelte.ts` sets `data-maker`, `data-maker-border`,
  `data-maker-glass` (Drake) and `--maker-hud`, `--maker-accent-dark/-light`,
  `--maker-fg-dark/-light`, `--maker-weight`, `--maker-glass`, `--maker-ink-<theme>-<token>` on
  `<html>`, and removes them while nothing applies. `makerRootState` names every key either way,
  so switching makers leaves nothing of the last one behind (tested). `lib/theme.ts` puts the
  setting on `<html>` as `data-maker-accent` (default | auto).

## Windows

- **Main window and telemetry display window.** Each runs `useMakerTheme()` with its own
  telemetry stream. The display window gets the setting with the appearance through the
  `storage` event, as it already does for the theme. The display window's own files
  (DisplayShell, DisplayBar, DisplayPages) are unchanged: the Cockpit and the CSS do it.
- **LAN view's paired page.** It has no settings. The PC's projection
  (`app/src-tauri/src/lan/project.rs`, `remote_event`) adds one field to each event, `maker`:
  `null` while the setting is Default; with Auto, the maker id of the ship the event shows,
  `other`, or `none` (no ship now: the page keeps the last one). Nothing else of Appearance is
  served. The backend tells LAN view the setting at start and on every save
  (`LanHost::set_maker_auto`). The page runs `useMakerTheme({ remote: true })` on that word.
  The class table is the same in Rust and TS; `app/tests/fixtures/maker-classes.json` is read
  by both test suites.

## Demo and renders

`?backend=mock&maker=<id>` (`aegis` ... `misc`, `other`, `unknown`): Ship maker on Auto and the
mock stream's ship a class of that maker (`DEMO_CLASS`) and its name (`DEMO_NAME`, so a Drake
render reads "Cutlass Black", not "Mock Gladius"); the mock's events carry the `maker` word, so
the paired page (`remote.html?backend=mock&maker=drake`) shows it too.

`app/scripts/render-maker.cjs` renders the main window, the display window and the paired page
for every maker and `unknown`, dark and light, and checks: `data-maker` and `--primary`; every
frame draws (none without a styled maker); every frame's own border is transparent; Aegis and
Mirai draw left and right differently; the card's fill is not clipped; a gauge set LOW draws
red; no page error.

## Tests

`app/tests/makertheme.test.ts`: the class table, every maker's sheet values, the hysteresis and
its session reset, the remote word and `resolveSeen`, `makerRootState` (every key set or
cleared), contrast of every accent and of every text token on Drake's glass in both themes,
`INK`/`CARDS` against app.css, and maker-borders.css itself: every selector needs `data-maker*`
on `<html>` (Default renders as before), every border has rules, rail and slant one per
position, Mirai's clip points per position, no `clip-path` on the card, LOW sets `--c` red, and
the ink the CSS reads is the ink `makerCssVars` sets.

## Not done

- Other Live telemetry panels (Missions, Session, the side tabs) take the accent colour but not
  the frames.
- The maker's own fonts and HUD backgrounds (out of scope: colour and borders only).
- No in-game check yet: the owner checks a few ships of each maker against the sheet.
