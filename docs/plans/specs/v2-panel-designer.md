---
title: "2.x panel designer: user-made panels, looks and overlays"
tags: [docs, plans, specs]
status: draft
updated: 2027-01-01
---

# 2.x panel designer: user-made panels, looks and overlays

Owner asks (2026-12-23): "need to design a mfd designer and features to build and theme uis and
elements maybe overlays too"; "not themes of our app but making configurable mfds/ panels and
overlays"; "lets work on it in 2.0 of the app along with the plugins and addons for user added
sounds themes etc".

Umbrella: [v2-plugin-framework.md](v2-plugin-framework.md). Sharing and user-added content:
[v2-content-packs.md](v2-content-packs.md). Signals: [v2-signals.md](v2-signals.md).

Builds on the interactive cockpit spec (`telemetry-interactive-cockpit.md`, on the branches that
carry the display window and LAN view; not in this worktree yet). That spec owns the panel
registry, the page grid, edit mode, layouts, several windows and layout sharing. This spec adds
the layer below it and the layer beside it:

- **below:** a panel the user builds from elements bound to signals, with no code;
- **beside:** a look (colours, shapes, type, effects) for display surfaces, apart from the app's
  own Appearance;
- **outward:** the same panels as stream overlays, and later over the game.

Words: an **MFD** is one display surface (a display window, a pop-out, a paired device, an
overlay source) showing a layout. A **page** is one screen of a layout. A **panel** is one tile
on a page. An **element** is one thing drawn in a panel. A **look** is how a surface is drawn.

## 1. Scope and non-goals

In scope

1. A panel format: elements, each bound to a signal, laid out on the panel's own inner grid.
2. A renderer for it (`CustomPanel`), registered in the cockpit panel registry as one more type.
3. A panel designer in the main window: catalogue, canvas, inspector, sample data.
   Several designs at once, an arrangement per screen shape, and touch, pointer or view-only
   screens (5.4).
4. Looks: a token set per surface, a look editor, built-in looks, a look per MFD and per page.
5. Small built-in panels written in the same format, so the format is proven by our own use.
6. Overlays made of the same panels (after the overlay becomes a plugin, umbrella P4).
7. Page logic: the rules that pick a page from what the player is doing, editable.

Non-goals

- **No code in a panel.** No script, no expression language, no markup, no URL, no remote
  image, no font file. A panel is data. Code is a tier 3 plugin of kind Panel (umbrella P6).
- **No change to the app's Appearance** (dark, light, ship maker). A look never restyles the
  main window's chrome, Settings or any screen outside a display surface.
- **No new data.** An element shows a signal from the catalogue or nothing. The wallet balance
  stays out (umbrella section 7, `identity.*`).
- **No new way to press.** A button element is the existing `ActionButton` behind the existing
  gate. No hold or repeat beyond what the cockpit spec allows; dangerous actions keep asking.
- **No marketplace** in this spec. Sharing is files, codes and pack folders
  ([v2-content-packs.md](v2-content-packs.md)).
- **No designer on a phone.** A device shows panels; it edits page order only (cockpit 4.3).

## 2. What a user can do when this is built

- Open **Cockpit > Designer**, pick "New panel", drag "Speed" from the signal list onto the
  canvas, pick "tape" in the inspector, set a caution above 900 m/s, save.
- Put that panel on any page of any layout, next to built-in ones.
- Pick a look for the Edge display, another for the phone, a third for the stream overlay.
- Change one colour of a look and see every surface that uses it follow.
- Copy a panel, a look or a whole MFD as a code or a file for a friend.
- Add one panel as an OBS source with a see-through background.
- Edit when the display flips page: "mining laser on: Mining page".

## 3. Panel format

One JSON document per panel. Version 1. Stored inside the cockpit layouts file (`panels` map,
by id) and exportable alone. Field names are this app's own.

```json
{
  "format": "starorg-codex-panel",
  "version": 1,
  "name": "Speed and heading",
  "size": { "default": [8, 6], "min": [6, 4], "max": [24, 12] },
  "needs": { "context": ["ship"], "empty": "No ship" },
  "title": "Flight",
  "elements": [
    { "kind": "readout", "at": [0, 0, 24, 12], "signal": "ship.speed",
      "format": "int", "unit": "m/s",
      "tones": [{ "above": 900, "tone": "warn" }] },
    { "kind": "tape", "at": [0, 12, 24, 6], "signal": "ship.heading" },
    { "kind": "button", "at": [0, 18, 8, 6], "action": "v_lights",
      "state": "control.lights" }
  ]
}
```

- `size`: page grid cells (the cockpit grid, 24 columns), as the registry needs.
- `at`: `[x, y, w, h]` on the panel's **inner grid, 24 by 24**, whole numbers. Whole numbers
  keep import checks simple (cockpit 8.2: "grid numbers whole and in range"). Elements may
  touch, never overlap, except inside a `stack`.
- `needs.context`: any of the Follow contexts (foot, ship, ground, quantum, mining, salvage).
  Outside them the panel shows `empty` and elements are not drawn.
- `needs.seat` (optional, no version step: an older build drops the key and shows the panel from
  every seat): any of `pilot`, `gunner`, `crew`, the seats of `game.mode` (a turret, mining and
  salvage turrets too, is `gunner`; a passenger or crew station `crew`). In one of the activities
  but in another seat (or walking about the ship) the panel keeps its place and says one line:
  `empty`, else "Pilot seat only", "Pilot or gunner seat only" and the like, else "Not now".
  Unknown seat words are left out, as unknown contexts are; a seat without a context is no need.
- `signal`, `state`: ids from the signal catalogue ([v2-signals.md](v2-signals.md), section 4).
  An id the build does not know draws the element as "not in this version".
- `action`: a game action name; must pass `trigger::valid_action_name`.
- Caps: 48 elements a panel, names 40 characters, labels 24, `text` 120, nesting depth 3.

### 3.1 Elements (version 1)

| Kind | Shows | Signal types | Own fields |
|---|---|---|---|
| `readout` | a number or word, label, unit, icon | any | `format`, `unit`, `label`, `icon`, `map`, `tones`, `align` |
| `text` | fixed words | none | `text`, `role` (title, label, note), `align` |
| `bar` | a level | number with a range | `label`, `tones`, `dir` (right, up) |
| `gauge` | a level on an arc | number with a range | `label`, `tones`, `sweep` |
| `tape` | a moving scale under a fixed mark | heading, altitude, speed | `step`, `span` |
| `compass` | heading on a ring | heading | |
| `lamp` | one state light | enum, bool, lamp level | `label`, `icon`, `map` |
| `lamps` | a row or grid of lamps | several | `items[]`, `columns` |
| `shield` | the shield diagram, with the seconds until a face that was hit starts to recharge (`8s`, `19+` at least, `~19` an estimate, `...` waiting) where the ring is large enough for 11 px type | shield faces; `ship.face1` to `ship.face6` (`.recharge`, `.recharge_in`) with it | `total`, `recharge` (`false` hides the seconds) |
| `spark` | a short history line | a series the history has | `window_s` |
| `timer` | a countdown or count-up | time, duration | `label`, `done_text` |
| `list` | newest lines of a feed | alerts, events, objectives | `rows` |
| `guns` | the seat's guns by name with their state, equal ones as one ("2× …"), as many as fit and "+3 more" | fixed: `ship.gun1` to `ship.gun8`, `ship.guns.total` | `rows` (1-8); no signal, no text |
| `nav_strip` | which way to turn to the destination, with distance, time and height | fixed: `nav.*` (nav.ts `STRIP_SIGNALS`); hidden until the player shows their position there, never on a stream | none |
| `nav_radar` | the destination and up to six places around the pilot | fixed: `nav.*` (`RADAR_SIGNALS`); the same | none |
| `body` | a plain figure seen from behind (head, torso, arms, legs, L and R under it), each part Game.log last reported injured filled in its tone with its tier on it (T1 danger, T2 warn, T3 minor, no tier warn), and drawn too small for the tier the injured parts listed as words under it ("L arm T1", body.ts `partWords`); OTHER and parts the cut words left out as words under it; "Turn on Read Game.log events" while that is off | fixed: `game.log.injuries`, `game.log.injuries.count` (body.ts `BODY_SIGNALS`); parses the words injuries.rs `Summary` writes (`Part::short`, " T<tier>", " · " between, cut at 64), pinned by `designerbody.test.ts` | none; added after U7 as an additive kind, format still version 1 (older builds draw "needs a newer version" and keep it) |
| `jump_view` | a quantum jump as a picture (jumpView.ts): spooling, a faint track fills; calibrating, a dot traces the portal's outline (hot behind the dot, cooling to the accent, all cool from 97 %); ready (`BEFORE_JUMP`, `SPOOLED`, `CALIBRATED`), the outline closed with one flare (`--panel-flash`); engage, two dots meet, a spark, the portal rushes past (1.3 s, only when seen going into travel from before a jump); in travel a tunnel of the portal's shapes with streaks, the time left as words under it, distance and progress where sent; the last 12 s (or the last 5 % without a time) a plain destination marker grows; cooldown, settled and dimmed; drive off says so, no data the missing dash | fixed: `ship.quantum.state`, `.spool`, `.calibration`, `.eta`, `.distance`, `.progress` (`JUMP_SIGNALS`); no destination kind: no signal says what a jump ends at (`nav.*` is the Navigation page's, position class), so always the marker | `style`: `auto` (absent: a `maker-*` look's maker, by its name or its accent, else `ring`), `ring` or one of the 17 maker ids; one SVG, moves only while calibrating or in travel, at most 30 fps, stopped off screen and in a hidden window, still where the look has no motion, reduced motion, performance mode, over the game and on a stream (PanelBody `stillParts`); added as an additive kind, format still version 1 |
| `qt_floor` | "Climb height": in SCM the lowest altitude for quantum travel, in NAV the metres still to climb with a bar and why no jump starts, or "QT clear est." (qtFloorPart.ts over `lib/cockpit/qtFloor.ts`; no wording of its own) | fixed: `ship.altitude`, `ship.vehicle_type`, the master and operator mode, the drive's state and spool, both fuels, and `pc.qt.*`; **this PC's own windows only** ("The names of places, on this PC only") | none |
| `button` | a stateful action button | `state` optional | `action`, `label`, `icon` |
| `stack` | the first child whose rule holds | none | `cases[] { when, elements[] }`, `else` |
| `frame` | a border or divider | none | `edge` |

Added in step U7 (older builds show them as "needs a newer version" and keep them):

| Kind | Shows | Signal types | Own fields |
|---|---|---|---|
| `levels` | two to six levels: rings inside each other, side by side, upright bars | numbers with a range | `items[] { signal, label, tones }`, `style` |
| `dial` | a round scale with a needle | number | `min`, `max`, `marks[]` (4), `peak`, `label`, `unit`, `format`, `tones` |
| `steps` | phases, the current one lit | rules | `steps[] { label, when, tone }` (8), `trail`, `label` |
| `progress` | how much of a goal is done | number | `goal` or `goal_signal`, `time`, `style`, `label`, `done_text`, `tones` |
| `chart` | one to three lines over time | series the history has, one unit | `items[]`, `window_s` (30-3600), `area`, `limits[]` |
| `banner` | the first message whose rule holds | rules | `items[] { when, text, note, tone }` (6), `calm` |
| `clock` | local time, UTC, session time | none | `zone`, `seconds`, `label` |
| `ship` | shield faces, hull as fill, warnings | shield faces | `hull`, `marks[]` (6) |
| `toggle` | a switch | a rule | `when`, `on`, `off`, `label`, `icon`, `enabled` |
| `selector` | choices, the one in force lit | rules | `items[] { label, action, when, icon }` (8), `label`, `enabled` |
| `stepper` | minus and plus round a value | any, optional | `minus`, `plus`, `signal`, `label`, `unit`, `format`, `enabled` |
| `page` | a page of the design | none | `go` (next, previous, follow, named), `page`, `label`, `icon` |

`button` also takes `states[] { when, label, icon, tone, look, action }` (8) and `enabled { when,
reason }`.

Rules that hold for all:

- **Formats** are a fixed list: `int`, `1dp`, `percent`, `distance`, `speed`, `heading`,
  `duration`, `clock`, `credits_delta`, `text`. No format string.
- **`map`** renames enum values (`DOWN` to "Gear down"). Plain text, capped.
- **`tones`** turn a value into `ok`, `warn`, `danger` or `dim`: `above`, `below`, `between`,
  `is`. A signal's own defaults apply when `tones` is absent (caution amber, major red), as
  bindings do (umbrella 3.3), so a dragged-in element is right with no setup.
- **`show`** on any element: a rule (3.2). Hidden elements leave their space empty.
- **Icons** are names from the icon set the app already bundles, by an allowlisted subset. A
  file cannot bring an icon.
- **A button's real action is always visible.** The label is free text, so a shared panel could
  call a self-destruct "Lights". Therefore: the import preview lists every button as
  "label: real action name"; a label that differs from the action's own name is marked; long
  press or right click shows the real name; dangerous actions are stripped from imports unless
  kept by hand and always confirm with the real name (cockpit 8.2, question 4).
- **Unverified control groups** (20 of 35 today) draw their state as unknown, never a guess.
- `N/A`, `NO DATA` and `NO SHIP` are values (signals spec): each element kind has one drawing
  for them. Stale data dims; it does not freeze silently.

### 3.2 Rules

One small shape, used by `show`, `stack.cases[].when`, `needs` and page logic (section 8):

```json
{ "any": [ { "signal": "control.gear", "is": "DOWN" },
           { "all": [ { "signal": "ship.altitude_radar", "below": 100 },
                      { "signal": "ship.speed", "below": 40 } ] } ] }
```

Operators: `is`, `not`, `above`, `below`, `between`. Groups: `all`, `any`. Depth 4, 16 leaves.
Pure function of the current signal values; no memory, no timers. Evaluated in TypeScript for
drawing and in Rust wherever the result decides what a surface is served (overlays, section 7).
One shared fixture keeps the two in step.

## 4. Renderer and registry

- `lib/designer/panel.ts` (pure): parse, validate, migrate, `elementsFor(panel, values)`.
  Node tests only.
- `components/designer/CustomPanel.svelte`: draws a panel document. Elements are Svelte
  components over the existing parts (`BigGauge`, `LampStrip`, the shield diagram,
  `ActionButton`, `HistoryPanel`'s line), not new drawings.
- Registry: one type `custom`, option `panel: <id>`. The catalogue sheet lists built-in types
  and the user's panels in one list.
- **Surfaces.** A custom panel is offered on a surface only when every signal it binds is
  served there. The designer says which surface drops it and why ("Phone: ship name is not
  sent to devices").
- **Rate.** Elements read the one `$state.raw` frame the page already has; no element
  subscribes alone. Numbers redraw at most 10 times a second (signals spec caps).
- **Built-ins as data.** About 30 small panels ship written in this format (speed, heading,
  altitude, G, fuel, hull, shields, power, lamps, gear and lights, quantum, vitals, oxygen,
  mission tracker, cooldowns, session, alerts). They are read-only; **Duplicate** makes an
  editable copy. The larger classic panels stay as components.

## 5. The designer

Entry: **Cockpit > Designer** in the main window. Three tabs: **Panels**, **Looks**, **MFDs**.
MFDs is the cockpit spec's layout editor, reached from here too; it is not rebuilt.

### 5.1 Panel editor

Three columns and a foot bar, the usual shape of a design tool:

- **Left, catalogue.** Tabs **Signals** (by family, searchable, each with its live value and
  type) and **Elements**. Dragging a signal onto the canvas adds the default element for its
  type (a level becomes a bar, an enum a lamp, heading a tape). Dragging an element adds it
  unbound.
- **Centre, canvas.** The panel at a real size, on the chosen surface frame: wide strip
  (2560x720), 16:9, upright phone, overlay on a checkerboard. Snap to the inner grid, a ghost
  outline while dragging, alignment guides, zoom to fit. Elements list below the canvas
  (order, select, hide in editor).
- **Right, inspector.** For the selection: Signal, Draw as (kinds the type allows), Label,
  Unit and format, Tones, Show when, Size and place as numbers. For the panel: name, title,
  sizes, needs.
- **Foot, sample data.** Live, or a sample: the mock's contexts (`?context=` walk), a saved
  recording played back, or sliders for the bound signals. A panel can be designed with the
  game closed.

Rules kept from cockpit 4.3: pointer events (no HTML5 drag and drop), 44 px handles on touch,
full keyboard path (grab, arrows, Shift + arrows, Enter, Esc) with a live region, a list editor
that does everything without dragging, Undo and Redo (50 steps), Cancel, Save, Duplicate.

Buttons in the editor are inert: nothing presses while designing.

### 5.2 Look editor

Two columns: tokens on the left, a live preview on the right (a fixed page of sample panels
covering every element kind and tone), with contrast figures beside it.

A look, version 1:

| Group | Tokens |
|---|---|
| Colour | `bg`, `surface`, `edge`, `heading`, `muted`, `text`, `accent`, `on_accent`, `track`, `ok`, `warn`, `danger` |
| Shape | `corner` (round, cut, square), `radius`, `edge_width`, `pad`, `gap` |
| Type | `face` (from the bundled list), `label_size`, `value_size`, `caps` |
| Effects | `glow` 0-1 (`glow_on`: all, edges), `scan` 0-1, `backdrop` (none, grid, dots), `motion` (none, fade, slide) |
| Frame | `frame` (`box`, `cut`, `bracket`, `elbow`, `none`), `title_at` (inside, in the frame's bar), `rail` (off, left, right), `rail_colors` (up to 6), `rail_marks` (off, on), `frame_marks` (off, corners), `edge_double` (off, on) |
| Variants | per element kind: bar `solid` or `segments`; gauge `arc`, `ring` or `segments`; readout `plain`, `boxed` or `row`; lamp `dot` or `tile`; button `flat`, `legend` or `pill`; tape `ticks` or `ladder` |

- **Contrast is checked while editing:** text on surface, muted on surface, on_accent on
  accent, each tone on surface. Below 4.5:1 (3:1 for large values) the pair is marked and
  **Save** names it; the built-in looks pass in a test (`contrast_tests.rs` gains them).
- **Tone colours stay distinct:** `ok`, `warn`, `danger` must differ from each other by a set
  distance, and a tone is never colour alone (icon or word with it).
- **Effects respect the machine:** off under reduced motion, off in the overlay's performance
  mode, off on a paired device by default.
- **See-through surfaces:** `bg` and `surface` take opacity. Over a game or a stream the
  background is unknown, so text gets an outline or the surface a floor of 60 % unless the
  user lowers it knowingly.
- **Where a look applies:** per MFD, with an optional override per page. `look: "app"` (the
  default in the main window) follows Appearance and the ship maker accent as today. The three
  overlay themes that exist (hud, dark, light) become three built-in looks with the same
  values, so nothing changes for a saved overlay.
- **Ship maker accent** stays a switch on top of any look: it replaces `accent` and the frame
  shape while seated, as the maker theme does now.
- **Several accents** (`palette`, optional, still version 1): `accents` (2 to 5 opaque colours),
  `spread` (`panels`, `parts`), `rows` (off, on: a coloured block beside each readout), `keys`
  (`plain`, `tint`). `lib/designer/palette.ts` says which accent goes where, by place and never by
  chance: a panel's frame, title and rail by its place in the page's list; with `parts` the
  instruments go on from there; keys by what they work on. A look without one draws exactly as
  before (golden test). An older build leaves the group out and draws the one `accent`. Also new:
  `frame.rail_size` (4 to 28) and the frames `tab` and `band`; an older build takes hud's frame for
  those and says so. `checkLook`: each accent 3:1 on the surface, its ink 4.5:1, and 20 (CIE76) from
  `ok`, `warn`, `danger` and every other accent; text 4.5:1 on a tinted key. A tint gives way to a
  key's on, unknown, warning and danger faces.
- **Themes**: built-in looks with `theme: true` (order 71 to 80, `THEME_IDS`), our own colours and
  shapes. Under the three common colour-vision deficiencies the states of each stay 18 apart, and
  every accent 12 from every state (tests).
- **A tone is never only a colour beside other colours:** a level in caution or warning (rings, list,
  columns), a bar whose tone word has no room and a progress carry a "!", outlined for caution,
  filled for a warning (`elements/ToneMark.svelte`). Rings side by side are gauges and say the word.
- An accent's track is as strong as the look's own, up to 30 %: under a solid one a nearly empty bar
  would look full.
- **Theme choice** (`viewer.ts` `pageLook`), first match first: the player's theme for that place
  (a look's id for the whole cockpit, or `maker`), the page's own look, `follow_maker`, `hints.look`.
  A theme that is gone is skipped, by a copy and by the captions too (`themeThere`). Kept beside the screen choice (`starorg.cockpit.<window>.theme`),
  never in a design; a display set's line may carry it. A copy takes it (`inTheme`). A paired
  device keeps its own choice: the PC's screen choice does not carry it, since that would change the
  LAN protocol and the device file for something the device can do alone.
- **The ready-made designs do not follow the maker** (2026-12-25): with themes that have several
  accents, a cockpit that changes with each ship would lose its own. "Ship maker's colours" in the
  picker does it for whoever wants it.
- Built-in looks: the three above plus four to six of our own, named and drawn by us. Read-only;
  duplicate to edit.

**Reference: a "starship console" look** (owner's picture, 2026-12-23). A flat black screen;
each panel wrapped by a thick coloured band that turns a rounded corner into a side rail; the
panel's title set in the band, right-aligned, in condensed capitals; the rail cut into blocks
of several pastel colours (orange, peach, lilac, mauve) with tiny marks on them; big pill
buttons whose fill colour is the state (lilac idle, yellow for the state that needs a look);
ring and arc gauges drawn as separate segments; a row list with a thin bar at the left, an
icon, a small label and a large value in a second colour.

What it asks of the format, all in the table above:

- `frame: elbow` with `title_at` the bar, and a `rail` with several colours. The rail is
  decoration: `rail_marks` draws fixed filler marks, never data and never text from a file.
- Button variant `pill`: the whole button is the state colour, label small, state large.
- Gauge variant `segments`, bar variant `segments` (exists), readout variant `row`.
- Two text colours in use at once (`text` for values, `accent` for labels and icons) and
  `caps` on, with a condensed face in the bundled list.
- Tones still apply on top: a state that needs attention is not shown by colour alone, so the
  pill keeps its word.

A user can then build this look, or install it as a pack. Whether one like it is **shipped**
is a separate call: the picture's style is a well-known film and television design that its
owner protects, so a built-in would be our own drawing under our own name (no franchise name,
no copied shapes or lettering), and the closer copy stays something users make or share
themselves. Open: owner's call on shipping one (section 12 gains it when decided).

**More references** (owner's pictures, 2026-12-23), each as what it asks for, not as something
to copy:

| Reference | Look it suggests | What the format needs |
|---|---|---|
| Phosphor-green wireframe sheets: thin one-colour lines, grids, boxed captions, tiny corner marks, a title tab on each box | "phosphor": one hue at several strengths on black, `frame: box` with corner marks, grid backdrop | `backdrop` (none, grid, dots), `frame_marks` (corner ticks), a one-hue mode where tones differ by strength and icon, not hue |
| A dark ship-operations board: a large 3D ship in the middle, thin cyan and white type, small orange accents, bar histograms, a layered area chart, level columns, a roster list, labelled tiles | "ops": near-black blue, cyan accent, orange for the one thing that matters | elements `model`, `chart`, `histogram`, `columns` (below); headings with a small square mark and a hairline under them |
| A glowing blue and orange asset sheet: bevelled metal frames, bright cut corners, radar scopes, globes, status bar lists | "bulkhead": `frame: cut` with a double edge, strong glow, orange `warn` doing most of the work | `edge_double`, glow on edges only; a `status list` is the `bar` element repeated, already possible |

Elements these add to the list, as version 2 of the format (none blocks version 1):

| Kind | Shows | Data it needs | Note |
|---|---|---|---|
| `model` | the current ship in 3D, slowly turning or fixed | the ship model card's own source | main window and display only; heavy, so one per page and never on an overlay in performance mode |
| `chart` | one to three history lines or filled areas on one time axis | series the history already keeps | no free axes: the time window and the series are picked from lists |
| `histogram` | recent values as thin bars | one history series | |
| `columns` | several levels side by side as stepped columns | several numbers with ranges | a `bar` group drawn upright |
| `backdrop` | grid, dots or rings behind a panel | none | decoration only; off in performance mode |

Not built, because the data does not exist: a radar or target scope, a map with contacts, a
target or vessel scan. The game's telemetry carries no contact or target data (cockpit spec,
section 1). A scope drawn with nothing real on it would be a lie on the screen, so it is not
offered as decoration either. A roster of people is main-window only and stays in the People
panel: names are `identity.*`.

### 5.3 Design references

Structure and behaviour only; fonts, colours and tokens stay this app's own.

- Editor shell (layers, canvas, inspector): the common three-pane layout of design tools.
- Look editor: token list beside a live preview with contrast badges
  (<https://21st.dev/@infiniterraetincelle/components/theme-token-studio>).
- Bar variant `segments`: <https://21st.dev/@educalvolpz/components/energy-meter>.
- Gauge variant `arc` with ticks: <https://21st.dev/@xevrion/components/xevrion-gauge>.
- Dense glanceable tiles: <https://21st.dev/@emiralbayrak038/components/ev-drive-widgets>.

### 5.4 Several designs, arrangements and screens

Owner ask (2026-12-23): "allow for more then 1 design and aragment as people could use a 2nd
screen a phoen tablet a xeon edge etc touch or non touch".

People run different hardware at once: a second monitor with a mouse, a wide touch strip, a
tablet on a stand, a phone, a stream. One design cannot fit them all, so:

**Designs.** A player keeps any number of MFDs (designs), each named, each with its own pages,
panels and look. Each screen in use is assigned one: every display window, every pop-out,
every paired device, every overlay source. The same design may be assigned to several screens.
Duplicate makes a variant ("Flight deck, phone"). Caps follow the cockpit spec's import limits.

**Arrangements.** One design holds one arrangement per screen shape, so it can move between
screens without being rebuilt. This widens the cockpit spec's `forms` (wide, desk, narrow):

| Shape | Roughly | Typical screen |
|---|---|---|
| `strip` | 32:9 and wider | wide touch strip, lying down |
| `wide` | 16:9, 16:10 | second monitor lying down, tablet lying down |
| `desk` | 4:3, 3:2 | tablet, small window |
| `tall` | 9:16, 10:16 | second monitor turned upright, phone or tablet upright |
| `column` | 9:32 and narrower | strip standing up |

- A screen uses the arrangement for its own shape; with none made, the nearest shape is
  reflowed (`reflow`, cockpit 4.2) and the editor marks it "automatic".
- Each arrangement is edited by itself: same panels, own places and sizes, and a panel may be
  left out of a shape (a phone need not carry everything a monitor does).
- A panel may also carry inner arrangements: `elements` is the default, `shapes.tall.elements`
  and so on replace it when the panel's own tile is that shape. Optional; most panels scale.
- Shape comes from the screen's size as it is now, never from what kind of device it is: a
  monitor mounted upright is `tall`, the same as a phone, and differs only in input kind and
  in how much fits.
- Turning a device picks the other arrangement at once; nothing is saved by turning.

**Input kind.** Each screen is one of:

| Kind | Means | The design then |
|---|---|---|
| `touch` | fingers, no hover | 44 px targets, 8 px gaps, swipe between pages, nothing hover-only, long press for detail |
| `pointer` | mouse or trackpad, keyboard | denser tiles allowed, hover detail, keyboard paths, right click for detail |
| `view` | nothing presses | buttons draw as state lamps; no page controls (overlays, a monitor out of reach) |

- Found by itself (a coarse pointer means touch; an overlay is always `view`), and set by hand
  per screen under Display window or This device. Stored with the screen, not in the design,
  so a shared design carries no assumption about the other person's hardware.
- A design may hint `made_for: touch | pointer | view`. It only drives a note on import
  ("made for touch"); it changes nothing.
- The designer checks the design against the kind of the frame being previewed: a button
  under 44 px on a touch frame, a detail reachable only by hover, text under the size floor.
  Each is listed with the element and a fix.

**Screen frames in the designer.** The canvas frame picker gains named frames and their turned
forms: second monitor 1920x1080 and 1080x1920 (a monitor can stand upright too), wide strip 2560x720 and 720x2560, tablet 4:3 both ways, phone
both ways, overlay, and a typed size. Each frame has a touch / pointer / view toggle. A side
by side mode shows two frames at once, to check a design on the screens actually owned.

**Getting a design onto a device.** The PC serves the ready-made screens and the user's own to a
paired device whose "Screens on this device" is on ([LAN view](telemetry-lan-view.md#screens-on-devices)). Display windows, pop-outs and overlays on the same PC read the layouts file directly.

## 6. Storage and sharing

- Panels and looks live in the cockpit layouts file, owned by Rust, saved with `base_rev`
  (cockpit section 5): `CockpitDoc` gains `panels: Record<id, Panel>` and
  `looks: Record<id, Look>`; `Layout.hints.look` becomes a look id; `Page` gains `look?`.
- Export kinds added to the layout file and code (cockpit 8.1): `panel`, `look`, and `mfd`
  (one layout with the custom panels and the look it uses, in one file).
- Import follows cockpit 8.2 unchanged in spirit: size caps, checksum, rebuilt by allowlist,
  preview before save, always a new named item, never touches a gate. Added for this spec: the
  button list (3.1), unknown signals and element kinds listed as "needs a newer version",
  `identity.*` signals listed by name.
- As a folder on disk and in a pack: [v2-content-packs.md](v2-content-packs.md).

## 7. Overlays

Today an overlay is a preset: a fixed widget list and cosmetics, served on loopback, read-only,
built by allowlist in Rust (`obs-overlay.md`). In 2.x the overlay becomes a sink plugin
(umbrella P4). Then:

- An overlay source can show **one custom panel or one page** in a chosen look, on a
  see-through background, at a size the designer states for OBS.
- **Rust decides what is served.** The saved panel is validated in Rust; the stream for that
  source carries exactly the signals the panel binds, minus any whose privacy switch is off,
  minus everything not on the overlay's allowlist. The page gets nothing else. Rules that
  decide visibility are evaluated in Rust for the same reason.
- **No buttons.** A `button` element on an overlay draws as its state lamp. The overlay server
  keeps no `POST` route.
- Privacy defaults stay: location, names, shard, ship name and CrimeStat off; the wallet never.
- The designer's overlay frame shows the checkerboard and the OBS width and height to type.
- "Any panel as an overlay": a **Use as overlay** action on a panel creates the source and
  copies its URL.

Later, not designed here: a click-through, always-on-top window over the game (borderless
games only). Decision 5 in section 12.

## 8. Page logic

"Follow what I'm doing" maps a context to a page with a fixed table. With rules (3.2) it
becomes editable:

- A layout has an ordered list: `{ when: Rule, page: <id> }`, first match wins, then a
  default page. `wait_ms` (default 1000) stops flicker; a manual pick still pauses following
  until the context changes, as now.
- Editor: a list of "when ... show ..." rows built from pickers. No tree drawing in version 1.
- The fixed table of today is the built-in rule list, so behaviour does not change until a
  user edits it.

## 9. Phases

Depends on cockpit stages 2 (registry, static layouts) and 3 (edit mode, layouts file), and on
P1 signals for ids.

| Phase | Ships | Needs | Target |
|---|---|---|---|
| D1 | Panel format, validator, `CustomPanel`, registry type, built-in small panels | cockpit 2, P1 | 2.0 |
| D2 | Panel editor (catalogue, canvas, inspector, sample data); screen frames, shapes and input kinds (5.4) | D1, cockpit 3 | 2.0 |
| D3 | Looks: tokens, built-ins, look editor, per MFD and per page | D1 | 2.0 |
| D4 | Share: `panel`, `look`, `mfd` kinds; packs | D2, D3, cockpit 4, content packs | 2.0 or 2.1 |
| D5 | Overlays from panels | D1, D3, umbrella P4 | 2.1 |
| D6 | Page logic editor | D1 | 2.1 |
| Later | Window over the game; panels drawn by tier 3 plugins | umbrella P6 | open |

### Built so far

D1 groundwork, pure TypeScript with node tests (branch `feat/v2-designer`). No Svelte component,
no registry type, no storage and no Rust twin yet.

| Module | Holds | Tests |
|---|---|---|
| `app/src/lib/designer/signals.ts` | the catalogue mirror (id, family, kind with unit, range, keys or severity, identity class, since, retired, verified, needs ship), `signalDef`, `isIdentitySignal`; generated by `app/scripts/gen-signals.ts` | `designersignals.test.ts`: the checked-in file equals a fresh generation |
| `app/src/lib/designer/rules.ts` | rule types, `validateRule`, `evalRule`, `ruleSignals`, `validSignalId` | `designerrules.test.ts` over `fixtures/designer-rules.json` |
| `app/src/lib/designer/panel.ts` | panel types (30 kinds and a placeholder), `parsePanel`, `migratePanel`, `buttonsOf`, `signalsOf`, `elementsFor`, `accepts`, `cleanText`, `validActionName`, the icon allowlist, `DANGEROUS_ACTIONS` | `designerpanel.test.ts` |
| `app/src/lib/designer/look.ts` | look types (every token of 5.2), `parseLook`, `contrastRatio`, `checkLook`, `lookToCssVars`, `BUILTIN_LOOKS` (hud, dark, light) | `designerlook.test.ts` |
| `app/src/lib/designer/shapes.ts` | `shapeOf`, `nearestShape`, `arrangementFor`, `inputKindOf`, `pressable`, `touchIssues` | `designershapes.test.ts` |
| `app/src/lib/cockpit/grid.ts` | cockpit 4.2: `collides`, `move`, `resize`, `compact`, `clampToRange`, `reflow`, `firstFree` | `cockpitgrid.test.ts` |

Readings taken where this spec is open, and differences from it (the conservative choice each
time):

- **Catalogue mirror.** Generated from the golden file alone; the golden file carries
  `verified` and `needs_ship` too (information only: the grow-only checks ignore them). Family
  is the id's first word.
- **Rules.** A leaf counts as a level: a group holding a group holding a leaf is depth 3.
  Empty groups, two operators in a leaf, texts over 64 characters or with control characters,
  and non-finite numbers are refused. A missing value (no data, no ship, N/A, an id this build
  lacks) never holds, `not` included. `is` and `not` compare type and value exactly. Unknown
  keys are dropped. The Rust twin is not written; the fixture is ready for it.
- **Nesting depth 3** is read as three levels of elements: a stack's children are level 2, a
  stack on level 3 is refused.
- **48 elements** counts nested ones, per arrangement (`elements` and each `shapes.<shape>`).
- **Stack children** use the same 24 by 24 grid and must lie inside their stack. They may
  overlap across cases and `else` (alternatives), not within one case.
- **Refused, not repaired:** a non-whole or out-of-range `at`, an overlapping element, a bad
  `show` or `when` rule, a missing or malformed signal id, a bad action drop the element; a bad
  optional field (format, tone, icon, sweep...) drops the field. Each is reported with a path.
- **Unknown element kinds** keep only their place and kind name (a `placeholder`); their other
  fields are not kept, so an older build that saves the panel loses them. Unknown signal ids
  are kept as written. Both are listed in `newer`.
- **A signal of the wrong kind** for its element (a text on a `bar`) is kept and reported
  (`wrong_kind`); the renderer should draw it as N/A.
- **Field limits chosen here:** unit 12 characters; title and `needs.empty` 40; `map` 16
  entries; `tones` 8, each with exactly one of `above`, `below`, `between`, `is`; `lamps` 16
  items, 1-8 columns; gauge `sweep` 180, 240 or 270; tape `step` 0.1-10 000, `span` 1-100 000;
  spark `window_s` 10-3600 and only the 8 series the history keeps; `list` rows 1-12 and only
  pulse, alert pulse or text signals; shield `total` is a yes/no; frame `edge` box, top,
  bottom, left, right; panel `size` heights 1-24, `min`/`max` widened to hold `default`.
- **Text**: one cleaner for panels, looks and rule words (`lib/designer/text.ts`): NFKC; C0, C1,
  every format character, line separators, invisible fillers, variation selectors and the tag
  block removed; combining runs capped at 2; lone surrogates removed; spaces collapse. A rule word
  the cleaner would change is refused. Markup is kept as literal words (never rendered as markup).
- **Icons:** 50 Lucide names the app already imports.
- **Dangerous buttons** are removed by `parsePanel` unless `source: 'stored'` or
  `keepDangerous`. `DANGEROUS_ACTIONS` is pinned against `trigger::DANGEROUS` and the sample
  data. A button counts as relabelled when its label differs from both the action's plain name
  and its id.
- **Action names:** no shared fixture exists for `trigger::valid_action_name`; the test pins the
  Rust doc comment of the rule instead.
- **`needs`** holds contexts and seats only; a `needs` rule (3.2) is not in the format yet.
- **Looks:** `edge` and `track` may be see-through too (the overlay's values are); a top-level
  `floor` (`on`/`off`) records a knowingly lowered surface. Faces: inter, jetbrains_mono,
  orbitron, barlow_condensed (OFL, one weight, 22 KB). Ranges: radius 0-24, edge width 0-6, pad and gap
  0-32, label 9-32, value 10-96 px. Missing or refused tokens take the hud look's values.
- **Contrast:** heading on surface is checked as well; tones need 3:1 only when `value_size`
  is 24 px or more. Pairs are measured on the surface as drawn (opaque), or over a backdrop
  the caller names; with a see-through `bg`, a surface under 60 % fails unless `floor: off`.
  Tones must be 20 apart (CIE76). Over a white backdrop the hud and dark looks fail for muted
  and the tones: the overlay relies on its text outline there.
- **Built-in looks:** only the three overlay themes, with the graphic style's values (the
  default); shape tokens approximate its frame (radius 3, bracket). Alphas are rounded to 8 bits.
  `contrast_tests.rs` does not read them yet.
- **Shapes:** a size takes the shape with the nearest ratio on a log scale (16:9 and 16:10
  `wide`, 21:9 `wide`, 1:1 `desk`, 3:4 `tall`). Ties go to the wider shape. A reflowed
  arrangement scales widths by the ratio of the two shapes. A hand-set input kind wins except
  on an overlay. The touch check covers button size only (not gaps, hover-only detail or text
  floor).
- **Grid:** `compact` never floats panels up; on fit pages an overlapping panel moves to the
  first free place or is left out. Scroll pages stop at 400 rows; 64 panels at most per call.

### Review fixes to the pure libraries (after U1)

An independent review found these; each has a test that failed before its fix
(`designerreview.test.ts`, `cockpitgrid.test.ts`, `designerlook.test.ts`, `designerpanel.test.ts`,
`designersignals.test.ts`):

- `humanName` and the grid's size ranges read their tables by own key: an action or panel id
  named `constructor` or `__proto__` no longer throws.
- Grid: over the 64-panel cap on a scroll page the moved or resized panel is kept; a move or
  resize that fails returns the items as given.
- `checkLook`: a see-through surface is measured over the bg actually seen (an opaque bg or a
  named backdrop); with a backdrop and floor on, at the 60 % floor drawn; with floor off over a
  see-through bg, over black and white, the worse counting.
- `parsePanel`: `issues`, `newer` and `identity` hold at most 200 entries each (`MAX_REPORT`),
  then one entry with the count that went (`newer` gains `what: 'more'`, `count`); newer and
  identity are deduped and list only what is in the output (an element dropped for overlap takes
  back what it noted and frees the element cap); tones, stack cases and shape keys stop at the
  scan cap of 1000; unknown shape names: the first four, cleaned. Size: callers apply the file
  caps before parsing (256 KB a file, 512 KB inflated); `textLength` refuses a panel over 256 KB
  (`PANEL_MAX_TEXT`) or a look over 64 KB (`LOOK_MAX_TEXT`) unread.
- A button is relabelled when its label, NFKC and lower case without white space, punctuation and
  `_`, equals neither the action's words nor its id (`isRelabelled`, used by the renderer too).
- -0 reads as 0; a rule leaf's fields are read once from its own keys; names every object has are
  never `map` keys; `evalRule` and `lookToCssVars` never throw on unparsed input; issue paths
  `title` and `floor` (was `.title`, `.floor`); a bad `text` is reported once; a name that is not
  text is reported.
- The signals mirror reads `verified` and `needs_ship` from the golden file; the `table.rs`
  scraping is gone.

### Built so far: step U1 (values, renderer, storage, built-ins)

Branch `feat/v2-designer`. Nothing here is the designer itself (D2); this is what it draws with.

| Part | Where | Tests |
|---|---|---|
| `telemetry_signals`: every plain signal's latest value on the bus, `{ version, seq, at_ms, values }` | `app/src-tauri/src/contract/signals.rs`, the default `TelemetryBackend::telemetry_signals`; TS `TelemetrySignals`, `SignalWire` in `lib/contract/telemetry.ts`; browser mock `lib/contract/mock-signals.ts` | Rust: every kind's encoding, identity canary (a bus seeded with the handle, the wallet balance, ship name, shard, location and contract title gives none of them); samples; TS: `designermocks.test.ts` |
| `cockpit_layouts_get` / `cockpit_layouts_save { doc, base_rev }` over `cockpit-layouts.json` beside `app.json` | `contract/cockpit.rs` (`CockpitBackend` half), `real/cockpit.rs`, mock in memory; TS `lib/contract/cockpit.ts`, `mock-cockpit.ts` | Rust: no file, rev counting, stale rev, 1 MiB cap on save and read, envelope, newer and damaged files, memory store, TS mirror, allowlists |
| Signal readings, rule adapter, tones, formats, staleness | `lib/designer/values.ts` (`readSignal`, `decodeWire`, `toRuleValues`, `toneFor`, `formatNumber`, `readingText`, `levelOf`, `isStale`) | `designervalues.test.ts` |
| One refcounted poller, 5 Hz while held, paused while hidden | `lib/designer/poller.ts`; `lib/stores/signals.svelte.ts` (`signals.hold()`, `latest`, `rule`, `stale`, `now`) | `designervalues.test.ts` |
| Layouts store | `lib/designer/layouts.ts` (`loadLayouts`, `docForSave`), `lib/designer/store.svelte.ts` (`designer.load()`, `designer.save()`) | `designerstore.test.ts` |
| 16 built-in panels as data | `lib/designer/builtins/` (`BUILTIN_PANELS`): speed, heading, altitude, G, fuel, hull, shields, quantum, countermeasures, power, system lamps, gear and lights, flight assists, vitals, alerts, mission tracker | `designerbuiltins.test.ts`: zero issues as an import, catalogue signals only (no identity, none retired), actions from the game's list, none dangerous, 44 px buttons at default size |
| Renderer | `components/designer/CustomPanel.svelte`, `elements/*.svelte`, `customPanel.css` | `designerrender.test.ts` (static rules); headless renders on the mock only |
| Preview (removed in U2) | "Custom panels (preview)" card on Live telemetry > Now (`CustomPanelsPreview.svelte`, `lib/designer/preview.ts`) | `designerstore.test.ts` |

**Value encoding** (`SignalWire`): NO DATA `null`; N/A `{ "special": "na" }`; NO SHIP
`{ "special": "no_ship" }`; bool, number (also counts and Unix ms), text as themselves; a state
`{ key, on, pending, caution }`; ratios a list (two decimals); an alert level `{ active, value }`;
a pulse `{ count }`. In `RuleValues`: a state reads as its key, an alert level as `active`, a pulse
as its count; missing values and ratio lists are absent, so a rule on them never holds.

Readings taken and differences from the spec and the cockpit spec:

- **Sources.** `telemetry_signals` reads the bus for every source (game, replay, mock): the Live
  screen shows whichever stream runs. Identity-class signals are left out by class, so the
  tracked contract's title and objective (identity) are never served either.
- **`seq`** is in the answer beside `version` and `at_ms` (not in the step's brief): an
  unchanged `seq` keeps the store's object, so nothing redraws.
- **The Rust mock** has no synthetic set of its own: its bus is filled by its synthetic stream,
  so the default method serves it. The browser mock makes values on sine waves while its stream
  runs (NO DATA otherwise); on foot, every ship signal reads NO SHIP; a replay reads alert
  levels N/A. `?context=` drives its step; `?seat=pilot|gunner|crew` the seat in a vehicle
  (`game.mode`, the stream's context and the frame's seat name; the pilot's otherwise).
- **Allowlists.** `telemetry_signals` and `cockpit_layouts_get` are on the display window's
  list; `cockpit_layouts_save` is main window only (cockpit 9 lists both for the display; the
  display edits nothing yet, so the narrower list). Neither command is served to a paired device.
- **Layouts file cap** 1 MiB (cockpit 5 says 512 KB; the step's brief says 1 MiB, taken). Caps
  kept by Rust: 256 panels, 64 looks, 16 layouts, ids `[A-Za-z0-9_-]{1,64}`, each body an object.
  A stale save is `stale`; a file from a newer version is never written over (`needs-decision`);
  a damaged or oversized file reads as empty (`state: damaged`) and the next save moves it to
  `cockpit-layouts.damaged.json` (from step U4: `cockpit-layouts.damaged-<unix ms>.json`, every earlier copy kept). `cockpit-layouts` is emitted after a save, payload
  `{ from, rev }`; no TS listener yet (the next step's designer needs one; the transport has no
  hook for it). The localStorage document of cockpit stages 1-2 is not moved (nothing writes it here).
- **Stored panels** are parsed with `source: 'stored'` (a dangerous button the user kept stays).
- **Stale** = no good read for 2 s, or `game.link` reads `stale`: the body dims to 55 % and the
  title bar says STALE.
- **`needs`** only hides the elements when the Follow context is known and not listed; with no
  context (no stream) the elements show and read NO DATA.
  The seat is read the same way: from `game.mode` in the panel's values, only while a Follow
  context is given (the app's screens, the cockpit display, a paired device, which then asks for
  `game.mode`); while it reads anything but a seat, on foot or EVA (none yet, loading, the menu)
  the panel shows. The editor, previews, pictures, replays and both overlays give no context:
  every panel draws there, as before (overlays gate parts by their own part conditions).
- **Seats on the ready-made screens** (defaults set for the owner to overrule): speed, heading
  and altitude stay the pilot's, and another seat gets a page of its own instead (Full dashboard
  and Pocket: Passenger, by a `game.mode is crew` rule beside the gunner's; Combat: Gunner and
  Passenger; Gunner, Mining: Passenger; Flight, Landing, Navigation, Controls pad: Aboard for a
  gunner or a passenger). The quantum readouts are for every seat. Gunner actions leave the
  Shields on / Weapons on power keys to the pilot. Doors and scan / hail stay the pilot's. A
  design may hold 10 pages (was 8) so both dashboards keep all of theirs; the Passenger page is
  last, so an older build that keeps 8 drops only it and its rule. `seatdesigns.test.ts` walks
  every ready-made screen in each seat and holds each page it shows to one "seat only" panel.
- **Wrong kind** (a bound signal its element cannot draw) is drawn N/A with the reason in the
  title; an identity binding reads "Not shown here"; an unknown id "Needs a newer version".
- **Unverified control groups** draw UNKNOWN with a dashed lamp, whatever the value says.
- **Buttons** are `ActionButton` (`size="bar"`, 44 px) with the panel label as its stateless text;
  the real action is its tooltip, and a caption "label → real action" shows when the label differs.
  Long press for the real name is not built (ActionButton blocks the context menu). On a `view`
  screen a button is its state lamp.
- **`list`** has no feed of lines on the bus (pulses are counts): it lists each time a pulse
  counted up (or a text changed) while the element is on screen, starting from the first value seen.
- **`spark`** reads the graphs' history (`telemetry.watchHistory()`), so it polls at 1 Hz on its own
  store, not the signal store.
- **Look tokens.** Drawn: every colour; corner, radius, edge width, pad, gap; face, label and value
  size, caps; glow (edges, or values too with `glow_on: all`), scan, backdrop grid and dots; frame
  box, cut, bracket, elbow, none; `title_at` bar; rail left/right with up to 6 colours and
  `rail_marks`; `frame_marks` corners; `edge_double`; every variant of bar, gauge, readout, lamp,
  tape, button. Inert or partial: `motion` fade and slide are the same (on: the panel's
  motion, `--panel-*` in customPanel.css, ui-ux-redesign.md 3.4; none: every timing none); `on_accent` is used only by the title bar and pill buttons; ActionButton keeps its own
  tone borders and icons inside the look's colours. Enumerated tokens are read from the
  `lookToCssVars` output into data attributes on the wrapper (CSS cannot branch on a variable).
- **Shapes.** The inner arrangement follows the panel's own tile size (`shapeOf` of the body).
- **Preview card** (removed in step U2, replaced by the "Your own screens" card): shown with a user panel saved or `localStorage['starorg.designer.preview'] = '1'`;
  page grid 24 columns of 40 px rows (two columns of whole panels under 860 px); hud look.

Not verified: the real backend against a running game (only the mock's synthetic stream and the
Rust tests' seeded bus were exercised); WebKitGTK and WebView2 rendering (headless Chromium renders
of the mock only); `cqh`/`cqw` container units and `color-mix` on the oldest supported webviews.

### Built so far: step U2 (the designer, D2 and D3, most of D4)

Branch `feat/v2-designer`. No Rust change: everything is `app/src`. User guide:
[telemetry-designer.md](../../telemetry-designer.md).

| Part | Where | Tests |
|---|---|---|
| Undo history (50 steps, typing in one field is one step) | `lib/designer/history.ts` | `designerhistory.test.ts` |
| Panel editor model: layers (an arrangement, or a case of a stack), add / move / resize through `grid.ts` (never overlapping), duplicate, reorder, patch, "Draw as", customise / reset a shape, the issue list (parsePanel + touch check, blocking ones), tile size, what the canvas draws | `lib/designer/editor.ts` | `designereditor.test.ts` |
| Rule builder model: edits by path, depth 4 and 16 leaves enforced, operators and values per signal kind, words | `lib/designer/ruleEdit.ts` | `designerruleedit.test.ts` |
| Signal and action catalogue for the pickers (identity never offered; the game's action list or the known ones) | `lib/designer/catalog.ts` | `designercatalog.test.ts` |
| Screen designs in the `layouts` array (`kind: 'design'`), parser by allowlist with caps, page editor operations, arrangements per shape | `lib/designer/designs.ts`; `layouts.ts` (`putPanel`, `dropPanel`, `putLook`, `dropLook`, `designsOf`, `putDesign`, `dropDesign`) | `designerdesigns.test.ts` |
| Look editor model: token edits, failures beside their tokens, figures, the sample page (every kind, every tone) | `lib/designer/lookEdit.ts` | `designerlookedit.test.ts` |
| Four built-in looks of our own: `phosphor`, `ops`, `bulkhead`, `conduit` | `lib/designer/look.ts` (`BUILTIN_LOOK_IDS`) | `designerviewer.test.ts` (checkLook, round trip, token ranges covered, no overlay colour reused) |
| Sharing: files, `SCL1.` / `SCL0.` codes, import preview, apply with fresh ids | `lib/designer/share.ts` | `designershare.test.ts` |
| Viewer helpers: refs, sample data, per-window keys, page steps, swipe | `lib/designer/viewer.ts` | `designerviewer.test.ts` |
| Store: item saves (`designer.change`) with stale handling, reload on `cockpit-layouts` | `lib/designer/store.svelte.ts`; `onCockpitLayouts` on every transport (`lib/contract/client.ts`, mock, remote) | through the node tests of the pure parts |
| Screens | `components/screens/DesignerScreen.svelte` (tabs Panels, Looks, Screens), `CockpitViewScreen.svelte`; `components/designer/*Tab.svelte`, `PanelEditor`, `PanelCanvas`, `ElementInspector`, `RuleBuilder`, `TonesEditor`, `SignalPicker`, `ActionPicker`, `LookEditor`, `LookPreview`, `DesignEditor`, `PageCanvas`, `DesignPage`, `DesignViewer`, `ShareDialog`, `ImportDialog`, `DesignerEntry`, `designer.css` | headless renders on the mock |

Readings taken where this spec or the brief is open, and differences:

- **Names.** The tabs are Panels, Looks and **Screens** (decision 1 says MFDs; the step's brief
  says Screens). The sidebar's COCKPIT group gains **Designer** and **Cockpit view**
  (`tele-designer`, `tele-view`). The Live telemetry "Custom panels (preview)" card and its
  developer flag are gone; a "Your own screens" card on the Now tab leads to both.
- **Keyboard on the canvases.** Arrows move the focused element (or page panel) one cell,
  Shift + arrows resize, Delete removes, Escape lets go; there is no separate grab step and no
  "put back" on Escape (Undo does it). The live region names the element and its place.
- **Not built in the panel editor:** alignment guides, a zoom control (it zooms to fit), "hide in
  editor", a typed frame size, side by side frames (the design editor previews every named frame
  instead), a recording played back or sliders as sample data (sample data is the mock's
  synthetic values for a chosen activity), editing `map` (kept as it is), stacks inside stacks
  (entered one level deep; the palette offers no stack inside a case), the surface check ("Phone:
  ship name is not sent").
- **Save** waits while an issue would drop an element (`bad_signal`, `bad_action`, `overlap`,
  `bad_rule`, an empty lamp row, an empty text...). Other issues are notes.
- **Stale saves.** A save that finds the file changed reads it again and makes the same item edit
  once more when that item is as the editor found it; otherwise a dialog asks to write over it or
  keep theirs. Deletes and undos are item edits too.
- **Looks.** Save waits for every `checkLook` failure (contrast, tones too alike, the floor), as
  the brief asks (the spec says Save "names it"). An imported look that fails is saved as it is
  and cannot be saved from the editor until fixed. The elbow frame was drawn as a tapered top
  border; it is now a band with a rounded outer corner, an inner fillet and a strip down the rail
  side (`customPanel.css`). The operations board's "heading with a square mark and a hairline" is
  not a token and is not drawn. No condensed face is bundled: Conduit uses Inter caps.
  The ship maker accent on top of a look is not built. `contrast_tests.rs` still does not read
  the looks.
- **Designs.** `{ kind: 'design', id, name, made_for?, hints: { shape, look }, pages: [{ id,
  name, look?, parent?, shared?, panels: [{ id, panel, tabs? }], forms: { <shape>: [{ p, x, y, w, h }] } }] }`; 24 pages,
  24 panels a page, 16 layouts in all (other objects in `layouts` are kept as they came). Pages
  are `fit: 'height'` only (12 rows). A panel added to a page goes into the shape being edited
  (made its own first) and into every other customised shape with room. Duplicate makes a
  variant with a new id, a name and a shape.
- **Input kind** is per window in localStorage (`starorg.cockpit.<main|display>.input`), set on
  Cockpit view; the design's `made_for` is a note on import only.
- **Viewer.** Cockpit view holds the stream while open (`createTelemetryView`, as Live telemetry).
  "Full window" is a fixed layer over the app window with Escape, not the OS fullscreen. The
  display window draws a design while `starorg.cockpit.display.design` names one (set from
  Cockpit view, followed through the `storage` event, no Rust command; cockpit 9 is not needed
  for it); with none stored, or storage blocked, Full dashboard from memory (corrected 2026-12-29: the
  display's own pages are gone). When the arrangement has no room for some panels on this
  screen, a line says so. Pop-outs and overlays show no designs (a paired device does, by its own route); Follow does not
  pick a design's page (section 8).
- **Sharing.** The file envelope is the layout file's with `kind` `panel`, `look` or `mfd`; a bare
  panel or look document is read too. Codes are built as cockpit 8.1 says; readings: the CRC-32 is
  of the minified JSON's UTF-8 bytes, 8 lower-case hex digits, base64url without padding, the
  inflated text capped at 512 KB by a counting reader. "Save as file" is the webview's download
  (no `cockpit_layout_export` dialog in Rust yet); import is the File API (size checked before
  reading) or pasted text or code. An element kind this build does not know is written back
  under its own name with its place. Packs are not built.
- **Mock.** `&designer=demo` starts the in-memory layouts file with a demo panel, look and a
  two-page design (synthetic); `?screen=tele-designer&dtab=...&dedit=<id>|new` deep-links the
  editors for renders.

Not verified: the real backend (only the browser mock ran; no Tauri window was opened), the
webview download for "Save as file" in WebKitGTK and WebView2, the `storage` event between the
two Tauri windows, pointer drag on touch hardware, `CompressionStream` on the oldest webviews
(they fall back to `SCL0.`), the cost of many custom panels at once on the display window.

### Built so far: step U3 (fit, Conduit, page logic, map, surfaces)

Branch `feat/v2-designer`, `app/src` only, no Rust.

- **Elements fit small cells** (`lib/designer/fit.ts`, `designerfit.test.ts`; `customPanel.css`,
  `ReadoutElement`, `TapeElement`): (2026-12-26) in a low, wide cell (a label above the value
  would be smaller than the look's label, and the cell is three times as wide as high) a readout
  puts its label beside the value ("FOOD 82%", `readoutFit` `beside`: the label up to 70 % of the
  line), decided by the cell alone so a missing value sits as a present one. (changed in step U6) a readout drops its label first, then its tone word (its
  colour stays; the screen reader text keeps every part), then shrinks down to the look's label
  size, last shows the value alone; a value is never cut with an ellipsis (`.cp-value` clips, and
  the fit keeps it from needing to). Widths are estimated from character counts (0.62 em a figure,
  0.78 em a bold capital, 8 % spare). Buttons: one line of label with an ellipsis inside the
  padding, the status line on its own row and left out under 58 px of height or 72 px of width; with
  a pointer (or view only) a button fills its cell however low, on touch it keeps 44 px. The shield
  total sits under the ring. The tape's pointer value is in a box (top centre across, at the mark
  on the left up and down); scale labels keep clear of it by its measured width or height, keep off
  the ends, and are left out where the tape is too short for their band. Lamps go to one line under
  34 px of height and show the state alone under 96 px of width. Checked in all 8 looks (7 built-in
  and the demo's) at the default, strip, tall and column shapes.
- **Conduit** replaces the rail console look (id `conduit`, was `console`): slate and teal instead
  of an amber band with pastel blocks; a narrow band (edge width 3) with a small outer corner
  (radius 8); rail blocks in graduated teal and slate with one rust marker, in a long-short rhythm
  (odd blocks span two rows, a renderer rule for every rail look); dot lamps; Inter caps. It still
  shows the elbow frame, the rail with marks, pill buttons, segmented gauges and row readouts. A
  test checks its band is teal and at most one rail block is warm.
- **Page logic** (section 8; `lib/designer/pageLogic.ts`, `designerpagelogic.test.ts`): a design
  holds `logic: { on, rules: [{ when, page }] (16 at most), default, wait_ms (0-10 000, default
  1000) }`, rebuilt by allowlist (rules invalid or naming a page that is not there are dropped,
  a default that is not there falls back to the first page; removing a page drops its rules). New
  designs start with the built-in list: today's Follow table (quantum travel, mining, salvage,
  ground vehicle, ship, on foot, in `followPage`'s order) as rules over `ship.quantum.state`,
  `control.operator_mode`, `game.in_ship`, `ship.vehicle_type` and `game.on_foot`, every row
  showing the first page, so nothing changes until it is edited. The Screens tab edits it as
  "When ... show ..." rows (RuleBuilder, page picker, move, remove), "Otherwise show", "Wait before
  switching", "Follow what I'm doing" and "Built-in list". The Cockpit view and the display window
  follow it on every signal read (5 Hz): a change shows once wanted for `wait_ms`; a page picked
  by hand pauses following until the matching row changes, shown as "Following paused" with
  **Follow again**; view-only screens show no page controls, so they never pause. Shared files
  carry the logic with page ids as indexes. Readings: `on` (absent in the spec) lets a design keep
  the logic but stop following; the "context" a pick waits on is the index of the matching row
  (or the default). **Rust evaluation is still needed** wherever a rule decides what is served to
  another device or an overlay (the shared fixture is ready); here rules only pick what this
  window draws.
- **`map` in the inspector** for readouts and lamps: a field per state key (yes / no for a bool,
  active / clear for an alert), empty meaning the game's word.
- **Where it shows** in the panel editor (`lib/designer/surfaces.ts`, `designersurfaces.test.ts`):
  this window, the display window (it serves `telemetry_signals` and `telemetry_trigger`, pinned
  against `display-commands.json`), a paired device (shown as part of a screen, [LAN view](telemetry-lan-view.md#screens-on-devices): `REMOTE_SERVED` still has no
  `telemetry_signals`), the stream overlay (not shown yet); identity and unknown bindings named per
  surface. Lamp items in a `lamps` element still have no `map` editor.

### Built so far: step U4 (review fixes)

Each with a test that failed before it where one could be written (`designersaveflow.test.ts`,
`designershare.test.ts`, `designerviewer.test.ts`, `designervalues.test.ts`,
`designerrender.test.ts`; Rust `contract::cockpit` and `commands` tests).

- **Display window in design mode** (`DisplayDesignShell.svelte`): joins the stream the main
  window runs, or starts and holds the chosen channel when opened alone (`joinStep`, `displayStartStep`); its hold keeps the stream when the main window lets go
  (Cockpit view or Live telemetry closed). The display's own bar stays (handle, Start / Stop,
  Follow, Mute, mode, Close) with no page tabs; the design's tabs are under it. The bar's Follow is
  the Live telemetry page's switch (lib/follow.ts); a design follows its own page logic, whatever it says.
- **Presses in Cockpit view**: the page wires the press book as Live telemetry does
  (`controls.configure`, `mainReady`, `sync`) and mounts its own `PressConfirm`; a question still
  open when Cockpit view or Live telemetry closes is dropped.
- **Nothing unread is lost**: panels and looks this version cannot read (a newer version, or
  damaged) are kept as they came (`LoadedLayouts.unread`) and written back by every save
  (`docForSave`); their ids are taken for new items (`panelIdsInUse`, `lookIdsInUse`). The Designer
  and Cockpit view say how many there are (`DesignerFileNotice.svelte`).
- **Unknown element kinds** keep their name and their own fields through a save in the user's file
  (`PlaceholderEl.raw`, written back by `toStored` with the place it has now); a shared file
  carries only the kind and the place; an import never keeps the raw fields.
- **A damaged file** is named in the Designer and in Cockpit view before the first save; the save
  moves it to `cockpit-layouts.damaged-<unix ms>.json` (a counter when that name is taken), never
  replacing an earlier copy (Rust, `keep_damaged`). `check_envelope` still reads the whole file as
  damaged for one bad id, one non-object body or a 17th layout: keeping the good entries would need
  Rust to carry the bad ones and merge them into every save (the TS side cannot hold an id outside
  the grammar), and the whole file is already kept intact under its own name, so nothing is lost;
  not changed.
- Smaller: duplicate page and design ids are renamed to an id nobody has (`unusedId`); a clock
  stepping back restarts a page change's wait; Full window is a modal dialog (focus kept inside,
  the page behind inert and not scrolling, focus back on "Full window"); the viewer is keyed by
  design and the page shown is kept per design (`VIEW_PAGE_KEY(win, design)`); a share code that
  would pass the import cap is not made (the dialog says to share the file); a look file's panels
  and a panel file's looks are not read; the canvas measures outside effect tracking with one
  observer; previews draw buttons as a still drawing (`preview`: no control states read, nothing
  presses) instead of a live `ActionButton`; the poller times a read out after 3 s (the data
  reads stale, polling goes on, a late answer is dropped); elements read the clock to the second;
  inflating a code is fed in 4 KB chunks; the catalogue on touch scrolls up and down and carries
  on a sideways drag (`touch-action: pan-y`).
- A Rust test calls `cockpit_layouts_save` from the display window through the real invoke guard
  (refused, `invalid`, before it runs) and `cockpit_layouts_get` (served).

### Built so far: step U5 (overlays from panels, the Rust rule twin)

Section 7, for one panel per source. User guide: [telemetry-overlay.md](../../telemetry-overlay.md)
("Panel overlay sources").

| Part | Where | Tests |
|---|---|---|
| Rust twin of the rule shape: `validate`, `eval`, `signals`, `to_json` | `app/src-tauri/src/designer/rules.rs` | the shared fixture `fixtures/designer-rules.json` (limits, every valid case rebuilt and evaluated, every invalid one refused), depth 50 and 120 |
| Allowlist projection of a stored panel for an overlay; look projection; served signal ids and values; sources by slot | `app/src-tauri/src/designer/panel_overlay.rs` | buttons as state lamps with no action anywhere, identity bindings never served, the wallet canary, CrimeStat behind its switch, hostile panels (10 000 elements, a 50-deep rule, markup ids, an icon outside the list, a control character, half cells, unknown kinds with fields), stacks and shapes, looks and sources |
| Serving: `/p/panel-<n>`, `/p/panel-<n>/events`, `/p/panel-<n>/probe`; the panel page's files (a chunk shared with the preset page routed once); a second pump | `app/src-tauri/src/overlay/panels.rs`; five hook lines in `overlay.rs` (module, `Core` field, `pages_now` counts panel pages, routes, the pump thread) | a loopback test: the page and its files, 404 for an empty slot, `hello` with the projection, `values` with only the bound, non-identity, permitted ids (no wallet, no unbound `ship.g`, no CrimeStat, no action name) |
| Sources in the layouts document (`overlays`, by slot) | Rust `CockpitDoc.overlays` (envelope: slots only, objects), TS `lib/designer/overlaySources.ts`, `layouts.ts` (`putOverlay`, `dropOverlay`) | `designerpaneloverlay.test.ts`; contract samples regenerated (`overlays: {}`) |
| The page | `panel-overlay.html`, `src/panelOverlay.ts`, `PanelOverlayApp.svelte`, `lib/designer/panelOverlay.ts`, `lib/designer/panelStream.ts` | `designerpaneloverlay.test.ts` (slot, source, values without trust, stream and reconnect); headless renders with a stand-in stream |
| Shared drawing | `PanelBody.svelte` (the drawing, every element component and `customPanel.css`); `CustomPanel.svelte` is now PanelBody over the window's signal store with the app's button and history line | `designerrender.test.ts` |
| Designer | "Use as overlay" (`PanelOverlayDialog.svelte`: name, look, size, CrimeStat; URL, Copy, OBS steps, the overlay switch's state), the source list (`OverlaySourcesList.svelte`: Copy URL, Remove with Undo); "Where it shows" says per binding what the overlay shows | `designersurfaces.test.ts` |

Readings taken and differences:

- **Slots, not ids.** The bridge router matches exact paths, so a source takes one of eight fixed
  slots (`panel-1`..`panel-8`), as the preset overlays have custom slots. No token in the URL, as
  for every overlay page (the guard and the loopback bind keep everything else out).
- **Where the sources live.** In the layouts document (`overlays`), beside the panels and looks
  they name, not in `config.toml`'s `[overlay]`, so the overlay's own settings code is untouched.
  The server reads the document through the backend (`telemetry_cockpit_doc`) when a page opens
  and every 2 s.
- **Privacy switches.** Each source has its own CrimeStat switch (the only plain-class signals the
  preset switches cover; every other one is identity class and never served at all).
- **Built-in panels** are not served by id (Rust does not carry the built-ins): "Use as overlay" on
  one copies it into the user's panels first.
- **Text** is cleaned in Rust without Unicode normalisation (no new dependency); rule words that are
  not already plain are refused, so Rust is never looser than TypeScript.
- **Security review fixes.** The page's config does not name the source's switches, so the pump
  compares the served set and the switches on their own and drops the values it last sent. The
  layouts document is read once a round for all slots (`slots_now`) and projected again only when
  it changed; the projection has one scan budget a panel (`SCAN_BUDGET`, 20,000 entries), takes
  back a refused element's signals from a journal, checks a place's range before the cast, and
  binds catalogue ids only (another id keeps its place as a placeholder). Sample data serves
  made-up values from the catalogue. With CrimeStat off, `alert.active.count` and `.severity` are
  worked out without its alerts and `alert.fired` is withheld (a counter cannot leave one out).
  The page drops its values when the link or the connection stops, and its panel after a failed
  reconnect (`panelPage`); a `beat` every second keeps a steady value from reading STALE. Panel
  pages count in the app's page count, its events and the stream hold, all set under one lock.
- **Not built:** a whole page as one source, page logic on an
  overlay (out of scope), history lines (N/A on the overlay), the bundle budget for the new entry
  (its closure is about 270 KB raw, with fonts separate), "Add to OBS" from the dialog
  (added since: v2-content-packs.md, step 3).
- **Rust evaluation** now exists for the rule shape; nothing served depends on a rule yet (rules
  still only decide what the page draws), so a rule deciding what another device or an overlay
  is sent is still to be wired where that arrives.

### Built so far: step U6 (built-ins as files, ready-made designs, makers' looks, catalogue version 2)

The ground for the built-in panels, designs and looks that bring this app level with the owner's
OpenXeon dashboard ("Built-in parity" below). No new element kind was needed.

| Part | Where | Tests |
|---|---|---|
| Catalogue version 2: 36 plain signals (the body, radar altitude, air density, boost, guns, power switches, jump distance and progress, session counts) | [v2-signals.md](v2-signals.md) section 4, `publish.rs`, `JumpProgress`; mirror, mock values, samples | `publish/tests.rs`, `catalogue.rs`, `designersignals.test.ts` |
| Text size: `size` (`m`, `l`, `xl`) on every kind that draws words or figures; Rust projects it for overlays | `panel.ts` (`SIZED_KINDS`), `fit.ts` (`SIZE_FACTOR`), `panel_overlay.rs`; "Text size" in the inspector | `designerfit.test.ts`, `designerbuiltins.test.ts`, Rust |
| Type grows with the screen: 1 up to a tablet, 1.43 on 2560x720, 1.5 on 1080p (`surfaceScale`); a panel on its own and an overlay keep 1 | `fit.ts`, `DesignPage`, `PanelCanvas` | `designerfit.test.ts` |
| Built-ins as files, found by a generated list | `builtins/panels/`, `builtins/designs/`, `builtins/looks/`, `scripts/gen-builtins.ts` | `designerbuiltins.test.ts` runs over every one |
| Ready-made designs: drawn on a chosen shape, **Open** and **Duplicate**, in Designer > Screens and in Cockpit view (its first screen while you have no design, "All ready-made" later); the display window shows one too | `ReadyMade.svelte`, `builtins/designs.ts`, `viewer.ts` (`pickDesign`) | `designerviewer.test.ts` |
| "Follow the ship's maker" on a design (`hints.follow_maker`): `maker-<id>` while in that maker's ship, kept on foot, forgotten with the stream; else the design's look; a page's own look always wins | `viewer.ts` (`pageLook`, `nextMaker`), `DesignViewer`, `DesignEditor` | `designerviewer.test.ts`, `designershare.test.ts` |
| Worked examples: the On foot group (8 panels), the On foot design (five shapes), the Drake look | `panels/foot.ts`, `designs/on-foot.ts`, `looks/maker-drake.ts` | as above, and rendered |
| Contact sheets and what only a browser can measure | `app/scripts/render-builtins.cjs`, `app/scripts/render/` | itself (`--strict`) |

Changes to the drawing that came with it (they show in every panel):

- **A figure keeps its name.** In a small cell a readout drops its tone word first (the colour stays,
  the screen reader text too), then shrinks beside its label, then drops its unit, and last its
  label. Before, the label went first, which left numbers nobody could name.
- Lamp words, bar heads, titles and button names shrink to their cell, to 11 px, before an
  ellipsis; a name under a figure or a timer to 9.5 px. Orbitron is measured as the wide face it is.
- **On a display at arm's length** (a type scale over 1) titles and names are at least 14 px times the
  scale, 16 in a narrow face, 12 in a wide one, whatever the look's own size (`labelSize`): on a
  2560x720 strip 18.9 px.
- A panel whose names do not fit in a wide face keeps it for its title and sets its body in the plain
  one (`namesTight`). A grid of lamps takes fewer columns before a name goes under 11 px (`lampColumns`).
- A gauge's figure and name grow with the ring. A bar's track grows with the screen.
- Each lamp sizes to its own cell. A very small warning light shows its name, with "!" when it is on.
- A button fills its cell, 8 px from the next one; with room its icon (now drawn) sits large above
  its name. An emote may be called "Wave" without counting as relabelled.
- "NO DATA" in a cell under 88 px is a dash; its words stay in the title and for screen readers.

Not done: the owner's in-game helmet button. The press gate's name rule (`trigger::valid_action_name`)
takes lower-case names only and the game calls it `toggleEquipHelmet`, so the app refused it (it takes that name now, `MIXED_CASE_ACTIONS`)
everywhere, not only in a panel. Not verified: a running game, WebKitGTK and WebView2 (headless
Chromium only), a real 2560x720 touch strip.

### Built so far: the game log (catalogue version 3, log watches)

| Part | Where | Tests |
|---|---|---|
| 81 signals `game.log.*` | [v2-signals.md](v2-signals.md) section 4, "Version 3" | `gamelog/tests_marks.rs`, `catalogue.rs`, `designersignals.test.ts` |
| Log watches: storage, matcher, Test | `starorg_core::telemetry::watches`, `gamelog/watch.rs`; commands `telemetry_log_watch*` (this window only: not the display window, not a paired device) | the same, `tests_telemetry.rs` (100,000 lines with eight slow patterns) |
| Settings section "Game log watches" | `components/settings/LogWatchesSection.svelte`, `lib/logWatches.ts` | `logwatches.test.ts` |
| Group "Game log": Session, Recent events, Log watches | `builtins/panels/gamelog.ts` | `designerbuiltins.test.ts`, contact sheets |
| A watch that is not set up: the reading `no_watch`, "Needs a log watch"; Cockpit view links to Settings | `values.ts`, `MissingFace.svelte`, `components/telemetry/LogWatchNotice.svelte` | `logwatches.test.ts` |

Not done: the link in the Designer itself and on the display window (the words show there); a watch's
own name in a panel (it stays on the PC, so a panel says "Watch 3" unless you label it); a stream overlay shows "N/A" for a watch
that is not set up.

### Built so far: step U8 (the ready-made set)

131 panels in 19 groups, 18 designs, 39 looks (17 makers), counted from the code on 2026-12-31. The
list, best first: **Full dashboard**, Flight, Combat, Controls pad, **Pocket**, Pilot essentials,
Everywhere, Tactical MFD, Quantum travel, Navigation, Landing, Ship systems, On foot, Mining controls,
Missions, Gunner, Ground vehicle, Session and server.

- **The two dashboards** hold the same nine pages (ship, combat, gunner, quantum, mining controls,
  salvage, ground vehicle, on foot, passenger) under the same page logic (`builtins/_dashboard.ts`): a
  gunner's seat; a passenger's seat (`game.mode` crew); an attack; gear down (Ship, whose flight panel turns to the landing); guns mode outside NAV; quantum mode
  while flying; then the Follow table. `designerdashboard.test.ts` runs it.
- **Order.** Over a page one thin line for the worst warning ("All clear" in small words while calm; combat
  and gunner have the full banner instead). While it warns it is drawn higher, over the titles of the
  panels below it and nothing else (`warningHeight`, measured in `DesignPage.svelte`), its words as
  large as the page's large readouts; the grid does not move, it takes no touch and does not breathe.
  Old readings keep it low, so STALE stays in sight. The strict render finds content under it. Then what the moment is about, what the ship has left, the
  keys, and last the compact rows (`panels/dash.ts`: you, the contract, notes). A smaller screen
  drops from the end, never swaps (test). Combat, Gunner, Quantum travel, Mining controls, Ground
  vehicle and On foot use the dashboard's own arrangements, so a thing has one place.
- **Calm is quiet.** A light that is fine is a dark tile; amber and red are for caution and fault; the
  accent fill is for keys that are on. A mode is never a caution. A bar that is too low tints its whole
  track. Nothing read: a dash in each tile and one line beside the panel's title.
- **One answer.** Threats, alerts and the server have one message each, the worst state. NAV mode
  rests the shields by design, so "Off in NAV" is quiet there and red anywhere else.
- **Names stay.** A name shrinks to 9.5 px before its figure stands without it.
- **Makers.** `type.value_face` (optional) gives figures and state words a plainer face than the names
  (Esperia, Gatac, Mirai, Anvil); the frame `underline` is Origin's. Amber glass is Drake's alone.
- **Drawing.** An element is keyed by place, kind and signal. Distances: metres to 10 km, km to
  10,000 km, then Mm and Gm. `render-builtins.cjs --overview` adds a sheet per screen with every design,
  `--sizes` writes the px of every word drawn.

Known: Full dashboard is for a monitor, a touch strip or a tablet; on a phone lying on its side its
keys fall under 44 px (Pocket is the one for a phone, either way up).

### Adding built-ins

One file each, no shared file to edit, so several people can add at once. (12-29) A panel that reads one
of this PC's own values (`pc.*`) also needs its name and ids in `PC_PANELS` of
`tests/designerbuiltins.test.ts`, and may be placed only in the designs named in `PC_DESIGNS` there, never
in their upright arrangement, which phones use:

| To add | Write | Notes |
|---|---|---|
| a panel | an entry in its group's file, `app/src/lib/designer/builtins/panels/<group>.ts` | one author at a time owns a group. Ids `builtin-<name>`, large versions `builtin-<name>-large`; an id is never renamed or removed: saved designs name it |
| a group | a new file there with `panels({ id, label, order, panels })` | orders used: 10 to 110 in tens |
| a design | `app/src/lib/designer/builtins/designs/<id>.ts` with `builtinDesign({ ... })` | all five shapes placed by hand; `follow` maps an activity to a page |
| a look | `app/src/lib/designer/builtins/looks/<id>.ts` with `builtinLook(...)`, or `makerLook(...)` for `maker-<id>.ts` | makers from order 100, colours from `lib/designer/makers.ts` only: ten from the app's theme, seven our own picks |

Then, in `app/`:

1. `node scripts/gen-builtins.ts` rewrites the three `*.gen.ts` lists. On a merge conflict in one,
   take either side and run it again.
2. `node --test tests/designerbuiltins.test.ts`: ids, signals and actions that exist, no identity, no
   dangerous action, no overlap, every figure named, 96 % of every screen used, 44 px buttons on every
   touch screen, contrast, tones apart.
3. `node scripts/render-builtins.cjs --out <folder> --strict --samples auto,none,na,low,high --panels <group> --designs <id>`:
   contact sheets at real sizes, and cut, overlapping or too small words. **Then look at every sheet.**

What makes one good, from the worked example:

- One question a panel. The value it is about is `size: 'l'` or `'xl'`; at most one `xl`.
- Tones use the limits of the alert rules (`alerts.default.json`), so a colour and an alert agree.
- Give `shapes` where the default would squeeze: a strip reads left to right, a tall tile stacks. The
  tile's own shape picks it, so a 24x2 tile on an upright phone uses `strip`.
- `size.min` is the smallest tile on a 1024x768 screen that still reads; `size.max` stops at the size
  where it is mostly empty.
- `tall` serves a 1080x1920 monitor and a 390x844 phone: two rows (140 px on the phone) at least for
  each panel, three for two rows of buttons, and leave panels out rather than squeeze them.
- A title never repeats the only label under it.
- A value never draws without its name, on a ready-made screen or at a panel's usual or smallest
  size: the render check flags it (`dropped`: a readout, a dial drawn plain or a stepper's value
  whose label gave way, `data-unnamed`; a lamp whose state word shows and name does not). The
  renderer keeps the name as long as it can: a readout puts a two-word label on two lines and
  shrinks its value to 9.5 px before the label goes (`readoutFit`); a lamp in a cell too small for
  name and state shows the name and gives the state word to the screen reader (a lamp in a warning
  tone says "!"), and a grid of them takes fewer columns where its names then fit (`lampColumns`).
  Where that is not enough, a shape or a size: Law stacks short of a strip, Surroundings is two by
  two on a wide tile. Kinds that cannot drop a name: a bar, gauge, timer and levels always draw
  their label (a long one is cut, which the check flags as `cut`); steps, selector heads and a
  wheel's hub are headings over items that name themselves.

### An upright phone: warn and widen

A phone held upright draws a design's tall arrangement in 390 px, so a size in cells made for a
1080 px screen comes out at a third of its width there (8 columns: 120 px): names cut, type under
the phone's 9.5 px floor, keys under 44 px. Owner's call: the editor warns and offers to widen;
the format does not change. `app/src/lib/designer/phoneFit.ts` is the pure part (no DOM, no
Svelte; in no bundle until the editor imports it):

- `panelFit(panel, [cols, rows], screen = UPRIGHT_PHONE, look.type?, measured?)` →
  `{ fits, box, need, reason, widen, by }`. `reason` is `too-narrow`, `too-low`, `both` or
  `none-fits`; `widen` is `[cols, rows]`, the narrowest size that reads, inside the panel's size
  range and the 24 by 12 page, never narrower than it is (no lower where a box that high reads).
  `by` says which layer spoke: `measured` (word it as a fact) or `rule` (word it as advice).
- `pageFit(places, panelOf, screen?, look.type?, measured?)`, places by id as
  `[col, row, cols, rows]` → `{ misfits, reflow, why }`: the panels that do not read, and the page
  with every widening done and the panels in the way pushed down in their own column, in reading
  order (`grid.ts` `compact`): no overlap, no other size changed. `reflow` is null with
  `why: 'no-room'` where that runs past 12 rows, or `'nothing'` to widen. A message line on the page
  (a bare 24 by 1 panel of messages) is left out and makes the other rows higher, as DesignPage draws.
- `loadMeasured()`: the table, its own chunk (90 KB, 7.5 KB gzip; the helper itself is 14 KB gzip
  with what it imports). The editor awaits it once and passes it on.
- `cellBox(screen, cols, rows)`: the px DesignPage draws (6 px round the page, 8 px between cells on
  touch, a lying phone's 640 px page, a message line's row 0.62 of the others).
- Screens: `FIT_SCREENS` are the upright phone (390 by 844, touch) alone and under a design's page
  tabs (784; a design of more than one page), each with and without a message line. Pass the one
  the page is drawn on.

**Measured layer** (`builtins/phonefit.gen.ts`, written by `node scripts/gen-phone-fit.ts`, which
drives the render check itself, `render-builtins.cjs` as a module): every built-in panel, every box
from 1 by 1 to its largest (or larger, where a built-in design places it so), on the four screens,
in three type classes (`FIT_CLASSES`: normal = Clean, StarOrg, StarOrg instrument, Light and Hud;
Bulkhead; Beacon), in the samples `auto` and `low`; a box reads where none of them has a finding.
A look takes the least class at least as large by `typeFactor`; past all of them the rule answers.
It is keyed by a hash of what a panel draws (`panelHash`: title, sizes, elements, shapes, where it
shows), so a changed copy of a built-in goes to the rule; `tests/designerphonefit.test.ts` fails,
naming the panels, when a built-in changes without a new table. Every box is drawn because reading
is not monotone: in Clean, 190 of 18836 boxes read where a wider one at that height does not, 126
where a higher one does not, in 50 panels (a tile's own shape picks another form of the panel;
`--grid` counts it). A full generation takes 85 minutes with the game running (`--keep <folder>`
resumes); 72 tiles a second, a dozen to a sheet (hundreds at once leave some unsettled).

After changing built-in panels, `node scripts/gen-phone-fit.ts --stale` draws only the panels whose
hash or box range no longer matches the table, and new ones; removed ones go and every other entry
is written back byte for byte (`--only <id,id>` names them instead). It takes 30 s for one panel of
12 by 6 boxes and 231 s for five, one of them 24 by 6, with the game running. Checked on 2026-12-27:
a scratch change to Speed's usual size made `--stale` redraw Speed alone, its entry equal to the full
run's but for the hash and to a targeted render of all its 1728 boxes; four more panels gave the same.
Until the table is redrawn the guard test fails, naming the panels and the command, and the app
stays correct: a panel without a matching entry is answered by the rule. The table also holds the hash
of the render check itself (`check`, of `render/inspect.ts`): when the check changes the guard test
fails and `--stale` draws every panel again (77 minutes on 2026-12-28). A change to the renderer
(`fit.ts`, an element, the CSS) is not hashed: draw the panels it touches with `--only`, or all.

**Rule layer** (a player's own panel, an edited copy, another screen, more type than every class):
a panel is known to read in two boxes the render check keeps clean on a phone: its smallest size
on a phone lying down (844 by 390) and the whole upright width at half its usual height. A box at
least as wide and as high reads where it draws the same arrangement of the panel (`shapes`); where
it draws another, its keys must keep 44 px after the gap between elements (`keyCells`).

Checked against the browser on 2026-12-27 (`render-builtins.cjs --panels all --frames phone-up
--cells every --samples auto,low`, 7 looks, 107 panels: the usual, the smallest and the full-width
tile), per class (a box is a fault where any look of the class has a finding):

| Class | Measured: reads / flagged / false alarm / missed | Rule: reads / flagged / false alarm / missed |
|---|---|---|
| normal | 196 / 103 / 0 / 0 | 109 / 103 / 87 / 0 |
| bulkhead | 194 / 105 / 0 / 0 | 35 / 105 / 159 / 0 |
| beacon | 238 / 61 / 0 / 0 | 3 / 61 / 235 / 0 |

On 2026-12-28, with the check for a value without its name and the table drawn again, normal:
measured 192 / 107 / 0 / 0, rule 109 / 107 / 83 / 0. At the usual size in the normal class the rule
passes 2 panels, the measured layer the 57 the browser draws whole. The rule's suggested sizes drew with 0 findings (`--at`, auto and low: 180 in
Clean, StarOrg and Hud each, 57 in Bulkhead, 80 in Beacon); the measured layer's are boxes the table
holds as reading. On the built-in
designs' own upright pages (213 placements, 109 of them under the panel's smallest size) the
measured layer flagged one, rightly: Navigation's Aboard page put Quantum at 10 by 4 under its page
tabs, where in quantum travel "of the jump" is drawn at 8.8 px (the design's own check draws that
page in a ship's values only). The page gives it 10 by 5 now, and the measured layer flags none.
The rule alone flags 125 of them.

### Built-in parity

Everything the owner's OpenXeon tiles show, beside what a built-in or user-made panel can show here.
**Have**: a panel exists (the package that built it in brackets, see "Work packages"). **v2**: needed a signal, added in catalogue version 2. **Element**: would need a new
element kind. **No data**: neither the frame nor the Game.log fold has it. **Identity**: the data can
name a person or a place, so no panel shows it.

**v1** is the first telemetry tile (`sc-telemetry`: layouts full, controls and strip; on foot, ship,
vehicle, quantum and gunner views). **v2** is the cockpit (`sc-missions`: flight, ground, mission,
farm, session, log, side and stats pages; the page is named) with its page documents (`mfd`).
`sc-mining` and `sc-gilly` are named in their rows. Read 2026-12-24.

| OpenXeon shows | v1 | v2 | Here, or the nearest thing | Status |
|---|---|---|---|---|
| **On foot** | | | | |
| Pulse, body temperature, large | yes | mfd onfoot | `builtin-vitals`, `-large` | v2, have |
| Health and oxygen rings | yes | ground, mfd | `builtin-vitals`, `-large` | v2, have |
| Food and drink | yes | ground | `builtin-food-drink` | v2, have |
| Air or none, outside temperature, radiation, gravity | yes | ground | `builtin-air` | v2, have |
| Cold, heat, radiation, low and high gravity notes | yes | ground | `builtin-body-warnings`, in words (Low, High, Critical); gravity as a figure in `builtin-air` | have: Full dashboard and On foot |
| Armistice, CrimeStat | yes | mfd | `builtin-zone`; `builtin-ship-notes` (CrimeStat takes the zone's place while there is one) | have: dashboard, foot and ship page |
| Intoxication | yes |  | `actor.intoxication` in `builtin-foot-more`, only above 0 | have; read as 0 in every recording |
| Place, the places around it, jurisdiction | yes | mfd, nav | `builtin-place` (`pc.place`, `pc.place.full`), this PC's windows only | have, 2026-12-29 |
| Ships nearby (classes from Game.log) | yes | ground | the count, `game.log.ships_nearby`, in `builtin-foot-more`; the classes stay on the Live telemetry page | v3, have: dashboard, foot page |
| Injuries by body part, with their tier (Game.log HUD notices, last reported) | yes | ground | `builtin-body` (the `body` figure, with health, oxygen and the worst body alert); `builtin-vitals` in words | v5, have: On foot, beside the vitals |
| Stamina, suit, armour, weapon (drawn or holstered), ammunition | no | no |  | No data |
| Quick actions: mobiGlas, starmap, inventory, flashlight, visor, helmet |  | ground | `builtin-foot-actions` | have |
| Helmet, with its air check |  | ground | the Helmet key warns where the last reading says no air (or in open space without a reading) and asks before it presses, on a panel and a device too | have |
| Emotes: favourites, pages of 34 |  | ground | `builtin-emotes-all`: every emote the game lists, in pages (the `emotes` element); `builtin-emotes` (8); any other in a panel of your own | have, 2026-12-29 |
| **Flight** | | | | |
| Speed, heading, heading tape | yes | flight | `builtin-flight-large` (dial and tape), `builtin-speed`, `-heading` | have, large too |
| Altitude, radar altitude, climb rate | yes | dial | `builtin-altitude`, `builtin-landing` | v2, have (P1) |
| Air density | yes | nav | `ship.atmosphere` in `builtin-altitude` | v2, have: not on the dashboards (peak G and the assists took its place) |
| G now, peak, why G-safe is not in force | yes | yes | `builtin-g` (dial, the peak as its mark), `builtin-assists`; G now with Peak beside it on the dashboards' ship page | have; the reason in words: No data as a signal |
| Boost ring, burning, spent | yes | yes | `ship.boost.engaged`, `.critical` | v2, have (P1) |
| Flight computer chips off their usual state (core, stability, command, gravity compensation, limiter, cruise, wind) | yes | yes | `control.ifcs.*`, `ship.cruise`; six of the seven groups are unverified and read UNKNOWN | part (P1): coupled, G-safe and ESP, also on the dashboards' ship page; the unverified groups are left out |
| Master mode and spooling | yes | yes | `control.master_mode` (the hatch is spooling) | have (P1, P6) |
| Gear, landed, VTOL, shape change | yes |  | `control.gear`, `ship.landed`; VTOL and shape change are signals for a panel of your own (unverified), in no built-in | v2, part: gear and landed |
| Seat name (gunner, crew) | yes |  | `identity.seat`; the role is `game.mode` | Identity |
| Ship name | yes |  | the Live telemetry page's cockpit; the model is `ship.class` | Identity |
| **Ship systems** | | | | |
| Rings for hull, shields, hydrogen, quantum fuel, boost | yes | yes, mfd | `builtin-hull`, `-fuel`; all five together | have (P2) |
| The stock figures of the ship's hull (hit points, armour) |  | yes | the Ships screen has them; the frame sends a share only | No data as a signal |
| Ten warning lights with flashing | yes | yes | `builtin-lamps` | have, large too (P2) |
| Nine power switches, what is off in words | yes | yes | `builtin-power` (six), `builtin-power-large` (nine; Main reads UNKNOWN until the game confirms it); what is off by name in `builtin-ship-notes`, `builtin-switched-off` | have: Ship systems; the words on the dashboard's ship page |
| Doors, door locks | yes |  | `control.doors`, `.door_locks` (unverified, read UNKNOWN); `control.sent.*`, what was last sent | have (P6, two-way buttons) |
| Trend lines |  | yes | `builtin-trends`, two charts over ten minutes | have: Ship systems |
| **Combat** | | | | |
| Shield faces with letters, off when the emitters are off | yes | yes, mfd | `builtin-shields`, `ship.power.shield_emitters` | v2, have, large too (P3) |
| Decoys, noise | yes | yes | `builtin-countermeasures`, `builtin-ship-notes`, `builtin-defence` | have: dashboard, ship, combat and gunner pages |
| Guns ready of fitted | yes | gunner | `ship.guns.*` | v2, have (P3) |
| Each gun by name with its state | yes | gunner | `ship.gun1` to `ship.gun8` (`.name`, `.state`): the `guns` element on the Combat and Gunner screens, and the Live telemetry page's cockpit; the game sends no heat or ammunition per gun | v4, have |
| Gimbals, staggered fire, light amplification, pips | yes | yes | `builtin-guns` (weapons, gimbals, pip, stagger; its strip shape weapons and gimbals only), a Stagger key; light amplification as a signal for a panel of your own | have; the stagger state is not confirmed by the game yet and reads UNKNOWN or a dash |
| Alerts: missile incoming, lock, collision, hit, shield down, hull, health, oxygen, fuel, pull up, heart rate, jump ready and arrived | yes |  | `alert.*`, a rule each (pull up unverified, heart rate off by default); a fired one is named on the display, a phone's screen and the full-window Cockpit view, as on the PC's toast; `builtin-alert-line` over every dashboard page, `builtin-threats`, `builtin-alerts-large`; Jump ready and Arrived in `builtin-jump-large`; the pulse turns red out of range | have |
| Radar or target scope | no | no |  | No data |
| **Quantum** | | | | |
| Jump state, arrival time, distance left, jump done | yes | yes, mfd quantum | `builtin-quantum`, `ship.quantum.distance`, `.progress` | v2, have (P4) |
| Spool, calibration, phase | yes | yes | `builtin-jump-large` (phases as steps), `builtin-quantum`; the dashboard's quantum page opens with the quantum mode, before the jump | have |
| Destination | yes | mfd | `pc.destination`, in `builtin-place` while there is one, this PC's windows only | have, 2026-12-29 |
| Quantum floor: clear, too low |  | yes | `ship.quantum.floor` (word only) | v2, have (P4) |
| Quantum drive cooldown | yes |  | the phase "Cool" (`ship.quantum.state`); the original shows a word only too | have |
| Quantum floor: how far to climb, the body |  | yes | `builtin-qt-climb` (the `qt_floor` element), this PC's windows only: the height names the body | have, 2026-12-29 |
| Quantum log kept by itself (each jump, its time) |  | yes | the newest arrival only (`game.log.quantum_arrived`) | absent |
| Estimated jump speed by drive |  | yes | not in the frame; needs the drive table | No data as a signal |
| **Mining** | | | | |
| In a mining vehicle (sc-mining) |  |  | `control.operator_mode` | have (P5) |
| Mining and salvage buttons | no | no | laser type, modules, salvage heads | have (P5), more than parity |
| Signature lookup keypad (sc-mining) |  |  | the Mining screen looks up the number the scanner shows; a panel takes no input | have, on the Mining screen, not on a panel |
| Refinery orders typed in, READY (sc-mining) |  |  | the Refinery orders card on Commodities has the same timers; `alert.refinery_done` counts the game's notices for a panel | another screen; have (P5), part |
| Laser power, charge, rock mass and resistance | no | no |  | No data |
| **Ground vehicle** | | | | |
| Speed, heading, hull, fuel, boost, six lamps | yes |  | the ship signals, by `ship.vehicle_type` | have (P4) |
| **Missions** | | | | |
| Tracked contract: progress, time left |  | yes | `builtin-contract` on the dashboard's ship and foot pages, `builtin-tracker`, `-large` | have |
| Contract titles, objectives, giver, active list, log |  | mission, log | the Live telemetry page and Missions & stats | Identity |
| Cooldowns: how many, the next ready |  | timers | `builtin-contract` (dashboard), `builtin-cooldowns` | have |
| Cooldowns by name with bars; back on the board |  | timers | the names are contract titles | Identity |
| Farming: runs, earned, per hour |  | farm | Missions & stats | Identity (titles), money |
| Session: played, done, accepted, failed, blueprints, disconnects, ships lost, deaths |  | session | `mission.session.*` | v2, have (P5) |
| Money: balance, net, income, spent, per hour |  | session | never in a panel (the wallet rule; net and rate come from the balance) | left out on purpose |
| Respawn countdowns of two named contracts, log, earnings per hour (sc-gilly) | | | cooldowns by name for every contract on Missions & stats; `mission.cooldown.*` for a panel | another screen; the names are Identity |
| Shard id, region, visits |  | side, session | `pc.shard`, `pc.shard.id`, `pc.region` and more, on the player's own screens; visits: Missions & stats | have, but the visits |
| Server health and score, ping, loss, server frame rate | yes | side | `mission.server.*`, `game.net.*` | have (P7) |
| Long-term statistics, regions, ships flown |  | stats | Missions & stats | not a panel (history, not live) |
| Arena Commander: map, wave, score |  | yes | that you are in Arena Commander, `game.log.place` in `builtin-log-session`; no map, wave or score | part; the rest: No data as a signal |
| Save this place |  | yes | a place | Identity |
| **Status** | | | | |
| Bridge and game link, stale | yes | yes | `game.link`; every panel dims and says STALE | have (P7) |
| Frame rate, frame time | yes |  | `game.perf.*` | have (P7) |
| Video memory | yes |  | in the frame, never seen; one more pair of signals if wanted | left out |
| Alert sounds, voices, packs | yes |  | the app's own Alerts settings | not a panel |
| **Controls** (26) | | | | |
| NAV, SCM; flight, guns, quantum, scan, mining, salvage, refuel | yes |  | actions and states exist | have (P6) |
| Gear, lights, shields, weapons, gimbals, G-safe, coupling, ESP, proximity | yes | mfd | `builtin-switches`, `-large`, `builtin-combat-actions` | have |
| Doors, locks, flight ready, request landing | yes |  | `builtin-doors`, `builtin-flight-keys` (Flight ready and ATC request side by side) | have |
| Ping, run scan, held | yes |  | a button taps; it does not hold (section 1) | have (P6), tap only |
| Ship power, thruster power | yes | mfd | dangerous: not in a built-in; in a panel of your own they ask first | left out on purpose |
| Hold and confirm tiers, reason on a dimmed button | yes | mfd | held 0.6 s: Shields, Weapons and G-safe off, doors open, doors and ports unlocked ("Hold to switch off"); dangerous actions ask; a refused press says why | have |
| Jump and damage effects | yes | yes | the jump view with the travel speed beside the time left; `hit` ("Flash on a hit") on bars, gauges and levels, on in the hull and shield panels | have, 2026-12-29 |
| **Layout** | | | | |
| Arrangement by activity: on foot, ship, vehicle, quantum, gunner | yes |  | page logic in Full dashboard and Pocket: a gunner's seat first, then an attack, gear down (the flight panel turns to the landing), guns mode, quantum mode, what you do | have |
| JSON pages, rules, reload on save |  | mfd | the Designer | have |
| Styles by ship maker (17), automatic | yes | yes | `maker-<id>` looks, "Follow the ship's maker"; data for all 17 (`makers.ts`) | have, all 17 (P7) |

**What identity costs, and a safe way (a proposal; decided and built for places on 2026-12-29, below).** Parity loses the place, the
destination, the ship's own name, contract titles and objectives, cooldown names and the shard. They
stay out because a panel, unlike the Live telemetry page, can be shared, shown on a stream or served to
another device, and nobody re-checks a panel each time. A safe way, if the owner wants it: a switch
"Show names and places on this PC" per window, off by default, kept with the window and never in a
design; the values go only through a second command that answers the main and display windows, never
`telemetry_signals`, the overlay projection or a paired device; elements bound to one keep reading
"Not shown here" everywhere else; the wallet balance is not among them. That needs its own step and
a security review.

**The names of places, on this PC only (as built, 2026-12-29).** The owner decided: place, destination and
climb height come to the panels, for this PC's own windows, **on by default** with a switch per window.
On by default because the Cockpit page it replaces always showed them on the same windows; what kept them
out was a panel's way to other screens, and that way stays shut below, whatever the switch says. Contract
titles, cooldown names, the ship's own name, people and the wallet are not part of it: they stay out.

- **The block.** The answer of `telemetry_signals` to this PC's own windows has `pc_values` beside
  `plugin_values`, not a second command: a map of the ids below, `null` for "no data". Absence means the
  answer is not for such a window, and reads "Not shown here". Built by `contract/pc_values.rs` from
  `TelemetryHost::latest_whereabouts()`; its revision counts into `seq`. A live frame older than the
  control states' limit has no place; a running replay's has. Game.log's where line stands in only where a
  live frame names no place.
- **Ids** (`lib/designer/pcValues.ts`, not in the signal catalogue, never on the bus): `pc.place` (the inner
  two names and the jurisdiction), `pc.place.full`, `pc.destination`, `pc.qt.floor` (metres) and `pc.qt.body`
  are in the picker's group "This PC only"; `pc.qt.air`, `pc.qt.min` and `pc.qt.read` are for the climb height
  alone. A name goes in a `readout`: the `text` element holds fixed words, no signal.
- **Guards.** A marker test: made-up names fed in are in this one answer and not on the bus, in a paired
  device's answer, the overlays' or the status. A word list over the source of all that serves, streams or
  sends (LAN view, overlays, bridge, MCP server: `nothing_that_sends_names_the_plugin_values`), and its twin over the frontend of the paired devices and
  the overlay pages. The game overlay's window may not ask for the signals. Rules refuse `pc.` in both twins
  (`fixtures/designer-rules.json`), so nothing served by a rule can depend on a place. The overlay projection
  knows `qt_floor` and draws it without a floor.
- **The switch**, "Place and destination": Cockpits > Display settings for each display, and above the open
  cockpit for the main window (it covers the Live telemetry page's too). Kept as
  `starorg.cockpit.<window>.places` (`display`, `display-2`, `display-3`, `main`), `0` for off, never in a
  design, a set or a pack. An open display follows it at once. Off, the parts read "Hidden on this window"
  and the display bar's and the Live page's own place line goes too. With storage blocked it shows.
- **Panels.** `builtin-place` (a line, bare as the warning line is: `isBare` in panel.ts; the destination
  joins while there is one) and `builtin-qt-climb`, in Full dashboard (Ship and Quantum) and Quantum travel.
  The warning line gave up ten of its 24 columns for the place on the strip, wide and desk arrangements. Not
  in the upright arrangements, which phones use, nor in Pocket. A phone or tablet on its side
  leaves such a panel out and its neighbours take the room (`pageWithout` in designs.ts, `isPcOnly` in
  panel.ts; a page of nothing else keeps them and reads "Not shown here"). The designer's live previews
  follow the main window's switch.

**The server you are on, on your own screens (as built, 2026-12-30).** Asked for by the owner: the shard and the
region, so that players see which server they are on; then the pieces of it one by one, the full id included.

- **Ids**, in the picker's group "This PC only": `pc.shard` (`USE1B · 020`), `pc.region` (`US East`), `pc.server` (both in one
  line, `US East · shard 020`), `pc.region.code`, `pc.shard.number` (with its zeros, as the game writes it and the app
  shows it), `pc.shard.id` (whole, as written), `pc.channel`, `pc.server.time` (seconds since the join, or since the game
  changed the shard) and `pc.queue.eta`. The `pc.` family already is in no catalogue, on no bus and in no rule.
  `identity.shard` and `identity.shard_id` are untouched and as blocked as before. The queue position and the count of
  disconnects were signals already (`game.log.queue_position`, `game.log.disconnects`) and have no twin here.
- **A block of its own**, `server_values`, not `pc_values`: the overlay over the game gets it too, and the switch
  "Place and destination" leaves it alone. Built by `contract/server_values.rs` from `TelemetryHost::latest_server()`;
  its revision counts into `seq`. `null` is no server, `{"special": "needs_log"}` is Read Game.log events off, and a
  recording reads N/A.
- **Source.** Game.log wins wherever it is read, also when it says "no server": it has the joins and the leaves,
  while a frame only repeats the last id. With the log off, the shard, its code, number and id come from the frames'
  `game.debug.shard_id`, held for 30 s at most and over no gap in the frames; the region, the time and the queue need the
  log. The channel is the one the stream is from. All need the live link to be connected, so closing the game
  clears them at once. An Arena match shows none.
- **An id of another shape** gives no name, code or number, only `pc.shard.id`, and that only for letters, digits, `_` and
  `-`, 64 at most: never an address. The game names no server but by its shard.
- **Guards.** `PanelPrivacy.server` is false on every design as read and set by the game
  overlay's host alone, so a stream's projection keeps the part and serves no value. Tests read what goes out: the
  stream sources' bytes, the bridge's routes, a device's answer, and the word list over the
  sources (`tests_plugins.rs`).
- **Elsewhere** the part keeps its place and reads "Not shown here", also on a phone, where a panel of places is left out.
- **`builtin-server-info`**, "Server info", in no ready-made cockpit or overlay: region, shard number and time large, the channel (and
  where there is room the disconnects) small. A panel's arrangement goes by its shape and not its size, so the full id, too
  long for a small tile, is left to a panel of one's own. "Not on a server" and "In an arena match" come by
  `game.log.place`, which a rule may read.

**Every key says what it really presses (2026-12-29).** The line "Press: <real action>" shows on any key,
switch, selector and wheel whose label says something else, also in an imported panel, whatever its state;
it goes before "State unknown", "Asks first" and a caution, which keeps its colour on the line. A key too small
for the whole line, and one whose answer ("Sending...") takes it, draws the real action as its name instead of
the label (`keyWords` in keys.ts); a wheel's slice is sized for the longer of both and is never an icon alone
(`sliceName`). So no size shows a misleading label alone. Steppers, page keys, the map and the sounds key stay as they were.

**Hold to switch off** (`lib/cockpit/offHold.ts`). A key on a panel, built-in or your own, takes a
0.6 s hold where the Cockpit page's buttons do, by the same code (`holdPress.svelte.ts`): a tap sends
nothing and says "Hold to switch off", "Hold to open" or "Hold to unlock". It follows from the action and its state,
so there is nothing to set: shields, weapons and G-safe while on (or not known to be off), doors that
would open, doors and ports that would unlock. Switching on, closing and locking are a tap. Power and
thrusters ask first, as before; the gear is a tap, as on the Cockpit page. Space or Enter held works
the same, a click from assistive technology presses at once. What is sent is one plain press, also
from a paired device (its body stays `{"action"}`). The Actions page and the quick bar stay taps.

**Two-way button (2027-01-01)** (`lib/designer/twoWay.ts`, tests `designertwoway.test.ts`). One key for a switch: its
face is the state now and its press does the opposite. No new element kind and no new field: a `button` with
`states`, so saved designs, devices, the overlay, streams and the MCP guide read it as before.

- **In the editor**: *Two-way button* at the top of *Controls*, a list of switches by name (`TWO_WAY`), which fills
  in the state words, icons and both actions (`addTwoWay`). A test holds the table against `action_state_map.json`.
- **Face**: the state is the large word. "Press: up" or "Hold: open" (`leadLine` in keys.ts) stands under it only
  where the state keeps 80 % of its size; the line of a misleading label ("Press: Lock doors") is never left out.
- **On its way** (`look: moving`, no action of its own) a key whose action follows its state takes no press,
  in saved designs too (`MOVING_WORDS`). Before, it sent the button's own action there.
- **Not reported by the game** (doors, door locks, VTOL): `control.sent.*` (v2-signals.md, version 10) in a `stack`. While it
  is `NONE` or has no value, `else` shows both explicit keys. That is plainer than a question: nothing to
  read, one press as before. Anything that reads `control.sent.*` (key, switch, lamp, value) is worded "Last sent: open"
  and is never lit; a key has the look `sent`, a dotted edge. A narrow key puts it on two lines, a low one says "Sent: open", a very small one "Open?".
- **Safety**: explicit actions only (ESP has just a toggle; its state is confirmed). The button's own action, for a
  state nobody foresaw, is the harmless half. The risky halves keep their hold or question, as they follow from the
  action and not from the state. A key just drawn ignores a press for 300 ms, as its place may have been another key's.
- **Ready-made**: `builtin-doors` (two two-way keys for four), `builtin-gear-key` (gear and doors),
  `builtin-gear-lights`, `builtin-switches`, `builtin-switches-large` (gear). Ids and sizes are unchanged.

**Emotes in pages, a jump's speed, a hit (2026-12-29).** What the display's own pages still had and a panel had not:

- **`emotes`** (`emotesPart.ts`, `EmotesElement.svelte`): every action of the game's emotes category as large
  keys, as many as fit, with a pager under or beside them; no list saved in the design. `builtin-emotes-all` on On
  foot and Controls pad. Not drawn on overlays; a paired device draws it from its own action list.
- **Travel speed**: `JumpSpeed` in `jumpView.ts` over `qtSpeed.ts`, beside the time left, marked *est.*
- **`hit`** (`hitPart.ts`, `HitMark.svelte`, `HitArc.svelte`): the part just lost shows and the edge flashes, by
  `damageFlash.ts`. The first reading, stale values, another ship, seat or link, and more than 3 s without a
  reading are a new baseline, never a hit. A panel's signals do not say that a replay was moved: a jump of more
  than that pause is a baseline, a shorter one onto a lower hull shows as a hit.
- **Reduced motion**, or a look without motion: the lost part stands in its colour for 1.2 s (`HIT_SHOWN_MS`,
  `hitShown.svelte.ts`), no flash; the jump view stands still. `scripts/render-motion.cjs` `hit-bars` checks it.

**The display window has no pages of its own (2026-12-29).** `DisplayApp.svelte` draws a cockpit, always: the one
picked, or Full dashboard. Gone from the window: the Missions, Session (with the Server card) and Actions pages, the
quick bar, the standby with its setup steps, dialling notes and passphrase, the away card, the Arena chip, and the
"Live telemetry is off" and "No 5.0 channel" screens. They stay on the Live telemetry page and, as before, on a
paired phone (`RemoteApp.svelte` over `DisplayShell.svelte`). While no stream can start, one line over the
cockpit says why and names the main window (`displayWhy` in display.ts).

**Full dashboard on a low strip (2026-12-29).** On a 2560x720 display at 150 % a page row is 31 px, so a titled
panel of two rows had 1 px words. The strip arrangements now give a titled panel three rows, bars and lamps
four, and On foot has its keys in two upright blocks, without More. `scripts/render-display.cjs` `pages`
measures every page at 2560x720, 1920x540 and 1280x360. Open: 1280x360 has 21 px rows, where some words of
Ship, Combat, Quantum, Mining and On foot are still cut (printed as notes).

### Work packages

Each owns the files named and nothing else; the generated lists are rewritten at each merge. A design
may use its own package's panels and any built-in that exists now. P8 starts when the others are merged.

| Package | Owns | Panels (rework = same id, better; new) | Designs |
|---|---|---|---|
| P1 Flight | `panels/flight.ts`, `designs/flight.ts`, `designs/landing.ts` | rework speed, heading, altitude, g, assists; new `flight-large`, `landing`, `boost` | Flight, Landing |
| P2 Ship systems | `panels/systems.ts`, `designs/systems.ts` | rework fuel, hull, power, lamps; new `reserves-large`, `power-large`, `switched-off`, `trends` | Ship systems |
| P3 Combat | `panels/combat.ts`, `designs/combat.ts`, `designs/gunner.ts` | rework shields, countermeasures; new `shields-large`, `threats`, `guns`, `defence` | Combat, Gunner |
| P4 Quantum and ground | `panels/quantum.ts`, `panels/ground.ts`, `designs/quantum.ts`, `designs/ground.ts` | rework quantum; new `jump-large`, `jump-check`, `drive-large`, `vehicle`, `vehicle-lamps` | Quantum travel, Ground vehicle |
| P5 Mining and missions | `panels/mining.ts`, `panels/missions.ts`, `designs/mining.ts`, `designs/missions.ts` | rework tracker; new `hover`, `mining-controls`, `salvage-controls`, `refinery`, `tracker-large`, `cooldowns`, `session`, `session-large` | Mining, Missions |
| P6 Controls | `panels/controls.ts`, `designs/controls-pad.ts` | rework gear-lights; new `modes`, `operator-modes`, `switches-large`, `doors`, `scan-hail` | Controls pad |
| P7 Status and makers | `panels/status.ts`, `designs/status.ts`, `looks/maker-*.ts` (sixteen) | rework alerts; new `alerts-large`, `link`, `performance`; looks Aegis, Anvil, Aopoa, Argo, Banu, Consolidated Outland, Crusader, Esperia, Gatac, Greycat, Grey's Market, Kruger, Mirai, MISC, Origin, RSI | Session and server |
| P8 Dashboard (last) | `designs/dashboard.ts`, `designs/dashboard-phone.ts` | none | Full dashboard (pages on foot, ship, combat, quantum, ground, mining, by page logic, follows the maker), Pocket (the same for a phone or tablet upright) |

### Built so far: step U7 (instruments and controls)

- **Kinds** (3.1): eight instruments and four controls, `button` with states. Left out for good:
  radar, target scope, artificial horizon and anything else the game sends no data for. "Rings" and
  "upright bars" are one kind (`levels`) with styles. One built-in panel each in
  `builtins/panels/showcase.ts` ("New instruments").
- **One press, one action.** No sequence, macro, timer or repeat; no press from a rule or from data.
  `lib/designer/keys.ts` (pure) says what a control shows and would send; `ControlKey.svelte` is the only
  component of a panel that holds the app's `ActionButton`, so the Rust gate, the allowlist, the
  debounce and the question stay as they were. The action is fixed at pointer (or key) down; when it
  changed under 300 ms before that, the click is stopped and the key says "It changed: press again".
- **States are the game's word.** Nothing read is never "off". A key whose one action does not depend on
  the state stays a normal key with a small "State unknown" (nothing read, or a control group not
  verified yet); striped NO DATA is only for a key that needs the state to know what it would press, and
  NO SHIP and N/A for what is not there. A key that flips a value is never called by one of its states
  (`controlName`: "Coupling", not "Decoupled" over COUPLED).
- **One action, one icon.** A key without a `state` or `icon` takes the ones its action is about
  (`aboutAction`); in the built-ins an action's own icon always wins (`builtins/_panels.ts`), so it is the
  same in every panel and shape (tests).
- **From outside**: caps for everything (8 states, 8 choices, 6 levels, 8 steps, 6 messages, 4 limits);
  dangerous actions are stripped in every state, choice and side; `buttonsOf` lists each of them for the
  import preview, relabelled ones marked; an `enabled` rule that cannot be read leaves the control shut.
- **Stream overlay** (`panel_overlay.rs`): the instruments by allowlist; a button with states and a
  switch become a `banner` of their state words, a selector `steps`, a stepper a `readout`; page keys are
  left out; no action name is served. A chart there starts empty and collects its own samples.
- **Key faces** (`controls.css`): lit is a filled accent tile, quiet a dark one, on its way a striped
  accent edge, caution and danger a corner and an edge, no data hatched. The state word is larger than
  the name. Every look and maker passes 4.5:1 for words on a lit key and 3:1 lit against quiet.
- **Values**: metres below 10 km, then km, Mm, Gm with three figures; whole numbers from ten million
  on as M, B, T. `gauge` has a start mark and scale marks, seen at 0 %.
- Not done: a value that swings round exactly 10 km changes unit with it (the format has no memory).

## 10. Tests and gates

- `panel.test.ts`: every element kind with every special value; caps; unknown kinds and
  signals; overlap refusal; migration.
- `rules.test.ts` and a Rust twin over one fixture.
- Registry walk: each built-in panel against `display-commands.json`, `REMOTE_SERVED` and the
  overlay allowlist.
- Wallet canary: a frame seeded with a balance never reaches a custom panel on any surface.
- Hostile imports (cockpit stage 4 list) plus: a mislabelled dangerous button, 10 000
  elements, a rule 50 deep, an `identity.*` binding, an icon name outside the allowlist.
- Contrast test over built-in looks; reduced-motion render.
- Shapes: nearest-shape pick and reflow for every pair of shapes; a turned device swaps
  arrangement and saves nothing; a panel left out of a shape stays out after a round trip.
- Input kinds: a `view` screen never renders a pressable button; touch checks flag a 43 px
  button and pass a 44 px one; an exported design holds no input kind of a screen.
- Renders: each built-in panel at minimum size, each look, dark and light, every surface frame.

## 11. Not verified

Pointer drag and resize on WebKitGTK inside the designer; glow and scan cost on a second
webview and in an OBS browser source; the oldest OBS Chromium the overlay page must run on;
which bundled faces are licensed for embedding in a served page; whether every signal a
built-in panel wants is in catalogue version 1.

## 12. Decisions

Owner, 2026-12-23: no preference between the options, "as long as it hits a usecase". So each
question takes the recommended option, and each is tied to the use it serves. Any of them can
be reopened.

| # | Decided | Use case it serves |
|---|---|---|
| 1 | The page is **Designer**, with tabs Panels, Looks, MFDs | one place to build a display |
| 2 | Inner grid of 24 by 24 whole cells; no free pixel placement | one panel reads well on a strip, a tablet and a phone; shared files stay easy to check |
| 3 | Seven built-in looks: the three overlay looks plus four new ones | a second screen in a dark room, a bright room, a stream, and one loud "cockpit" style |
| 4 | Custom labels on action buttons, with the real action in every import preview and one press away | button boxes in the player's own words, without a shared panel being able to mislead |
| 5 | A window over the game is **later**, after overlays from panels (D5) | players with one monitor; not built until the borderless, Wayland and focus limits are measured |
| 6 | D1 to D3 are 2.0 work, built beside P2 and P3; D1 first, since everything else draws through it | a 2.0 that shows something new on screen, not only a new framework underneath |
| 7 | Any number of designs, one arrangement per screen shape (strip, wide, desk, tall, column), and an input kind per screen (touch, pointer, view), stored with the screen | a second monitor, a phone, a tablet and a wide touch strip in use together, each with a layout that fits it |

Each phase names its use case before it starts; a phase that cannot name one is dropped.
