---
title: "Telemetry display: a second window for the Corsair Xeneon Edge"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Telemetry display: a second window for the Corsair Xeneon Edge

Tracking issue: [#104](https://github.com/voidput/starorg-codex/issues/104). Branch
`feat/telemetry-display-window`, cut from `origin/dev` `2d73115`.

A second app window, **Telemetry display**, made for the Corsair Xeneon Edge: a 14.5" touch
panel of 2560x720 (also usable upright at 720x2560). It shows the Live telemetry page's content
in a wide, short layout and is driven by touch. The main window stays as it is.

## Scope

- Live telemetry only. No other screen changes. The relay stays off and its notes are not
  touched; the display never mounts a relay control.
- The wallet balance is never stored or shown: only the deltas the Session, Farm and Missions
  panels show today. No new money field.
- No real player data or game data in the repo; mocks stay synthetic.

## What the window is

- Opened and closed only from the Live telemetry page of the main window: a labelled button
  "Open telemetry display" / "Close telemetry display" next to Start/Stop. Never reopened at
  app start, no tray entry, no shortcut.
- Label `telemetry-display`, URL `index.html?window=display`, title "StarOrg Codex telemetry
  display", borderless (`decorations: false`), resizable, default 1920x540 (three quarters of
  the Edge, where the cockpit fits; on a primary screen narrower than 2134 px, nine tenths of its
  width in 32:9: `display::default_size`), minimum 640x240.
- Its own bar (56 px, two rows upright): a drag handle with the title, link state, channel, the
  "Now" word and the short place; the page tabs; **Fullscreen** / **Exit fullscreen**;
  **Close**. Every control has an icon and a text label.
- Keyboard: Tab order is the bar then the page; focus rings as in the main window; Esc leaves
  fullscreen, F11 toggles it; the tabs follow the WAI-ARIA tabs pattern (Left, Right, Home, End).

## Pages

Three pages in a horizontal scroll-snap strip: swipe, or tap the tabs. A page contains only its
vertical overscroll (`overscroll-behavior-y: contain`, x `auto`): contained on both axes, it kept
every sideways finger drag from reaching the strip, so a swipe never changed the page.
`render-display.cjs` swipes with touch events (CDP), not `scrollTo`, to catch that.

| Page | 2560x720 (CSS 1707x480) | 720x2560 (CSS 480x1707) |
|---|---|---|
| Cockpit | `Cockpit layout="strip"`: four columns (status, flight, ship, pilot and systems) | the cockpit's portrait rules: one column, large numbers |
| Missions | `MissionsPanel wide`: from 1400 CSS px three columns (open contracts; cooldowns over Farming now; recent runs) | stacked |
| Session | `SessionPanel wide` (values in four columns) and `ServerPanel` side by side | stacked |

`wide` is the display's only: the main window's Live page keeps its two-column Missions and
three-column Session values. A long recent-runs list still scrolls on the Missions page.

Cockpit columns: (1) ship, seat, place, armistice and CrimeStat, warnings, lamps, quantum;
(2) speed and readouts; (3) hull, shields, hydrogen and quantum gauges, boost, shield faces;
(4) health, oxygen, food and drink, vitals, systems, "Off". Standby, on foot and away use the
cockpit's own bodies. With Missions or Game.log off, the two other pages say so in one line and
point to Settings in the main window. With the feature off, or no 5.0 channel, the whole window
says so and the bar stays (Close is always there).

Alerts, History, Actions, Events and People, Stats and Recordings stay in the main window.

## Touch rules (only inside the display)

All scoped to the display's root, so the main window is unchanged:

- every control at least 44x44 CSS px, at least 8 px between neighbouring controls;
- no text selection, no callout and no context menu on long press;
- nothing needs hover; information shown only in a tooltip (`title`) also shows as text;
- pages scroll by touch (`overflow-y: auto`, vertical overscroll contained), no custom gesture
  code; no drag and drop;
- the shown page is in the Tab order (`tabindex=0`, a 3 px inset focus ring), so arrows and
  Page Up/Down scroll it once focused: WebKitGTK does not focus a scroller by itself;
- reduced motion: tab taps jump instead of scrolling smoothly.

### Type size: webview zoom

The panels use 11.5-13 px type for a desktop window. Rather than forking every panel's sizes,
the display's webview is zoomed from Rust from the window's short side:
`zoom = clamp(min(w, h) / 480, 1.0, 3.0)`, rounded to 0.05, applied at creation, on resize and
on a scale change. Settings > Interface size does not apply to the display.

| Window (logical px) | Zoom | CSS viewport | 11.5 px text on the panel |
|---|---|---|---|
| 2560x720 | 1.5 | 1707x480 | 17.25 px |
| 720x2560 | 1.5 | 480x1707 | 17.25 px |
| 1920x540 | 1.15 | 1670x470 | 13.2 px |
| 1280x360 | 1.0 | 1280x360 | 11.5 px (as the main window) |

A reviewer measuring computed CSS sizes sees under 16 px: the device size is what counts, and
the render check asserts computed size times `devicePixelRatio` at the Edge sizes. The one
10.5 px label (BigGauge's "LOW") is raised to 11.5 px under the display.

The 16 px rule is for the Edge, at any OS scale: zoom times scale is the panel's physical short
side over 480, so 2560x720 at 125 % (a 2048x576 window, zoom 1.2) or 150 % (1707x480, zoom 1)
reads the same 17.25 device px (a test pins it). A 1920x540 or 1280x360 window at 100 % is a
smaller screen showing the same layout smaller, as the brief asks ("scaling sensibly"); raising
its zoom further would push the cockpit off the page. Under 16 px there is by design.

## Shared stream

Telemetry events were already emitted app-wide (`app.emit`), so a second webview that listens
gets the same frames: no second reader, no second game connection. What changes is who keeps
the stream running.

- **Holds.** The command layer keeps a set of window labels that want the stream
  (`ScreenHolds`). `telemetry_start` adds the caller. When another window already holds the
  stream and it already streams that channel (not a replay), the start answers the status
  without restarting (same session number).
- **Joining sends the state.** The stream sends the link state, context and Game.log view only
  when they change, so a joiner would see none of them until the next change (with the game
  closed or a quiet log: standby instead of "closed", no Game.log place). The join makes the host
  send all three at once (`TelemetryHost::resend`, the same event `attach` sends); the first
  window gets it again, harmlessly.
- **The display listens from its open** (`telemetry.follow()`), not only after a start of its
  own, so a replay the main window plays, or a stream it has not joined yet, shows its frames.
- **`telemetry_release`** removes the caller; the last one out stops the stream exactly as the
  screen's close did before (including the bridge's detach). The Live screen's close now
  releases instead of stopping.
- **`telemetry_stop`** stays the explicit stop for everyone (Stop, Back to live, the cockpit's
  Start). The holds stay: the next Start by either window starts it again, and the last window
  out still stops whatever runs then.
- A replay is never joined: a window starting a channel during a replay starts the channel
  (as before). The display does not hold a replay the main window plays: a replay start leaves
  only the window that plays it holding (`replay_for`), so that window leaving the Live page
  stops the replay as before.
- A webview closed by the user runs no JS cleanup, so the display's `Destroyed` window event
  releases its hold in Rust.
- **`telemetry-status`** (`{ from }`, the window label) is emitted app-wide after a start, stop,
  release, replay start or control, configure or record. The other window's store reads the
  status again; its own events are ignored.
- **Alerts** sound and toast in the main window only; the display sets `quietAlerts` (warnings
  still show in the cockpit band).
- The display has no Stop and no channel picker: it follows the channel the main window streams.
  In standby it offers the cockpit's own Start, which (as in the main window) stops and starts
  the stream again for both windows.

## Window lifetime

- Main window closed for real (not hidden to the tray): the display closes too, so the app
  exits as before. Hidden to the tray: the display stays, its hold keeps the stream, tray Quit
  ends both.
- Single instance and deep links still only show the main window.

## Position, size and fullscreen

The app had no window-state pattern (no plugin; the main window is fixed at 1200x780,
centred), so this stays simple:

- The display writes `{ width, height, x, y, fullscreen, monitor }` to its `localStorage`
  (`starorg.telemetry.display.window`, shared by both windows of the origin), debounced 500 ms
  on move, resize and fullscreen changes. The last page is kept too
  (`starorg.telemetry.display.page`).
- The main window passes it to `telemetry_display_open`. Rust clamps the size and uses the
  position only when it lies on a current monitor; otherwise the window is centred.
- Fullscreen is restored only when the window can be put on the monitor it was on: exactly one
  current monitor has the saved name (on Linux Tauri's name is the monitor's model, so two alike
  cannot be told apart), and the session is not Wayland. It then moves to that monitor first.
  Never fullscreen on an unidentified monitor: it could cover the game.
- Wayland (KWin and others; `gpu::session_now`, as GTK picks its backend): a client cannot set
  its position, and a fullscreen request lets the compositor pick the output (likely the active
  one, the game's), so the display always opens windowed at the saved size there; the user moves
  it to the Edge (Meta+Shift+Arrow, Alt+F3 > Move to Screen, or a KWin window rule on the title)
  and taps Fullscreen. See [linux](../../linux.md).

## Security

- New capability `telemetry-display.json` for that label only: `core:default` plus
  `core:window:allow-start-dragging`, `core:window:allow-set-fullscreen`,
  `core:window:allow-close`. `default.json` is unchanged (main keeps `core:default` only). A
  test pins both.
- Zoom is set from Rust; the webview has no zoom permission.

## Tests and checks

- Rust: `display.rs` (`zoom_for` and the same device size at any OS scale, `sanitize` with
  Wayland and twin monitors, `default_size`, the window-event reactions including the main
  window's close closing the display); two-window hold tests over IPC on the mock backend
  (second start keeps the session, release from one keeps streaming, from the last one stops,
  stop is for every window, the display's destruction releases, a replay is not joined and is
  held by the window that plays it, a joiner gets link, context and Game.log at once, the status
  event goes out for start, stop, record, release and configure); command list parity; the
  capability files.
- TypeScript: `tests/display.test.ts` (query, pages, geometry, orientation, `joinStep`, and source checks:
  the context-menu handler and 44 px rule, the root pick in `main.ts`, the Live screen releasing
  on close, no relay component in the display, the capability files).
- `scripts/render-display.cjs`: headless Chromium against `vite preview` with the mock backend,
  touch on, dark and light, 2560x720 (1707x480 at DPR 1.5), 720x2560, 1920x540 and 1280x360;
  asserts no horizontal overflow, 44 px targets and 8 px gaps, device text size at the Edge
  sizes, no vertical overflow of the cockpit at 2560x720 and 1920x540 in a ship (and how far
  each other page scrolls), the context menu prevented, tabs by tap, by a touch swipe both ways
  and by keys, the shown page focusable. Writes PNGs to `.tmp/renders/display/` (never committed).

## Not verified here

Real Edge hardware, real touch input (WebKitGTK touch scrolling, long press, touch drag of a
borderless window on Wayland), Windows (WebView2), and resizing a borderless window by touch.

## Follow-ups (not in this change)

- Wayland: `gtk_window().fullscreen_on_monitor` by the remembered monitor name (needs a direct
  `gtk` dependency), or a "Next screen" button.
