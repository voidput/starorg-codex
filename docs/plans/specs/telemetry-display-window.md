---
title: "Telemetry display: a second window for the Corsair Xeneon Edge"
tags: [docs, plans, specs]
status: active
updated: 2026-12-29
---

# Telemetry display: a second window for the Corsair Xeneon Edge

Tracking issue: [#104](https://github.com/voidput/starorg-codex/issues/104). Branch
`feat/telemetry-display-window`, cut from `origin/dev` `2d73115`.

A second app window, **Telemetry display**, made for the Corsair Xeneon Edge: a 14.5" touch
panel of 2560x720 (also usable upright at 720x2560). It shows the Live telemetry page's content
in a wide, short layout and is driven by touch. The main window stays as it is.

> **2026-12-29: the display window shows a cockpit, always.** Its own pages (Cockpit, Missions, Session, Actions),
> their tabs, the quick bar under them, "Page it shows" and "Actions page" are gone from the window; see
> [v2-panel-designer](v2-panel-designer.md). [Pages](#pages), the display part of
> [Follow what I'm doing](#follow-what-im-doing) and the page choice under
> [Actions page and quick buttons](#actions-page-and-quick-buttons) say how it was, and still describe the paired
> page (`RemoteApp.svelte`), which keeps its tabs over the same components. The bar, window modes, touch rules,
> zoom, shared stream, place and size below hold as they are.

## Scope

- Live telemetry only. No other screen changes. The relay stays off and its notes are not
  touched; the display never mounts a relay control.
- The wallet balance is never stored or shown: only the deltas the Session, Farm and Missions
  panels show today. No new money field.
- No real player data or game data in the repo; mocks stay synthetic.

## Several displays and display sets (2.0)

Up to six display windows ("slots"; three until 2.2); everything below holds for each of them.
`DISPLAY_SLOTS` (display.ts) and `Slot::COUNT` with `DISPLAY_LABELS` (display.rs) set the number; a
Rust test compares both with the capability file.

- **Labels.** `telemetry-display` (slot 1), `telemetry-display-2` to `telemetry-display-6`.
  `display::slot_of(label)` and its TS twin `slotOf` read them strictly; `Slot` is 1 to 6 on the
  wire too. The page of slot 2 is `index.html?window=display&slot=2`; slot 1 has no `slot`.
- **Commands.** `telemetry_display_open { req, focus, slot, place }`, `_close`, `_status` and
  `_mode` take `slot` (left out: 1, or in `_mode` the display that asks). `place` puts a display
  that is open where `req` says, by the reopen that Wayland frame changes use (its hold on the
  stream stays). `DisplayOpenRequest.on` names a monitor by name and place, so two of one model
  differ. `DisplayStatus` and the `telemetry-display` event carry `slot`.
  `telemetry_display_windows` (main window only) lists the open ones with mode and monitor.
- **Permissions.** The capability lists the six labels, no glob. `display_may_call` holds the
  one command list to every label that starts like a display's, so one that is nearly right gets
  no more. A display changes only its own mode.
- **Own state.** `display.ts displayKeys(slot)`: slot 1 keeps the names from when there was one
  display, the others are `starorg.telemetry.display.<slot>.window|frame|page|shown|audio`. The
  screen design is `starorg.cockpit.display|display-<slot>.design` (`viewWin`). "Actions
  page", "Cockpit buttons" and Follow are one switch for all.
- **"Open on…" lists monitors** (`displaySets.ts openTargets`), not slots. A monitor's line opens a
  closed display there (the one last on it, else one never placed, else the lowest, which says it
  forgets its old place) or replaces the cockpit of the display that is on it; no other open display
  is touched. "Another window" opens a further one. Wayland: a new one opens fullscreen there.
- **Monitor names.** `DisplayMonitor.name` stays the system's name (a device path on Windows) and is
  what saved places are matched by; `model` beside it is what people read (`monitor_models.rs`:
  `QueryDisplayConfig` on Windows, matched by device path; elsewhere the name is the model).
  Without one: "Monitor 4". `monitorPlaces` says where each sits.
- **Cost.** A slot that is closed has no window. Each open one is a webview and receives every
  telemetry event; the stream itself is shared.
- **Sounds.** With "Play sounds in the display window" on, only the lowest open slot plays
  (`playsHere`); another display asks which lower ones are open and stays silent until it knows.
- **Display sets.** `lib/displaySets.ts` (rules, read as untrusted), `stores/displays.svelte.ts`
  (carries them out). Kept in `starorg.telemetry.displaySets` (localStorage), not in the layouts
  file: `{ v: 1, sets: [{ id, name, entries }] }`, a line being `{ kind: 'window', screen, screen_name, monitor, mode }`
  or `{ kind: 'device', device, device_name, screen, screen_name }`,
  at most 12 sets, 3 windows and 8 devices each, names of 40 characters. A line of a `kind` this version does not
  know is left out; a newer `v` is shown as such and never written over. Windows come first:
  window line n is display n.
- **Phones and tablets in a set** ([LAN view](telemetry-lan-view.md#screens-on-devices)). One line per device, by its id; the names are
  only for what is said once it or the screen is gone. A device paired again has a new id, so its line reads
  "no longer paired". Opening calls `lan_device_screen` per line, after the windows and one after the other
  (`sendDevices`); a line that stops (`deviceStop`: no LAN view in the build, not paired, LAN view off or not able to
  listen, screens off, a pack's screen, a missing one) never stops another, and the result has one
  line per device. Nothing is turned on by opening a set. "Opens now" follows from the device being
  connected when it was sent; the device does not report what it shows.
- **A set of devices only** leaves open displays as they are, and the button sends it again instead of closing
  (there is nothing of it to close). Opened at game start it opens no display, so the background
  hold on the stream is let go at once. Close all is about windows only.
- **The button** (`DisplayButton.svelte`) is one component everywhere. What was opened last is
  `starorg.telemetry.display.last` (`slot:n` or `set:<id>`); "Open the display when the game
  starts" opens that.
- **Wayland.** See [Position, size and fullscreen](#position-size-and-fullscreen).

## What the window is

- Opened and closed from the main window: a labelled button "Open cockpit" / "Close
  cockpit" (Live telemetry next to Start/Stop, its quick settings) with a menu of sets and cockpits,
  and the page Cockpits ([cockpit-group](cockpit-group.md)). Never reopened at
  app start, no tray entry, no shortcut.
- Label `telemetry-display`, URL `index.html?window=display`, title "StarOrg Codex telemetry
  display", windowed or borderless (see [Window modes](#window-modes)), resizable, default 1920x540 (three quarters of
  the Edge, where the cockpit fits; on a primary screen narrower than 2134 px, nine tenths of its
  width in 32:9: `display::default_size`), minimum 640x240.
- Its own bar (48 px, one row that never wraps, upright too): a drag handle (borderless only)
  with the title, link state, channel, the "Now" word and the short place; the page tabs;
  Follow, Mute, Start / Stop; the mode, one button naming it that opens the three choices
  (**Windowed**, **Borderless**, **Fullscreen**, a radio group; a disclosure, focus on the
  checked choice when opened, closed by Escape, a press elsewhere or focus moving away);
  **Close** (not when windowed: the title bar has one). Every control has an icon and a name;
  the visible words drop to the icon on a narrower bar (the title below 1100 px, Follow, the
  mode and Close below 1400 px, Start / Stop below 1100 px, Mute below 560 px), the full name kept for screen
  readers.
- Keyboard: Tab order is the bar then the page; focus rings as in the main window; Esc leaves
  fullscreen, F11 toggles it (back to the frame it had); the tabs follow the WAI-ARIA tabs
  pattern (Left, Right, Home, End), the modes the radio group pattern (Left, Right).

## Window modes

Owner ask (2026-12-21): a borderless window is hard to resize on Linux/Wayland (KDE) and Windows
(no edges, no handles). Three modes, picked in the display's bar or in Settings > Live telemetry >
Display window (**Telemetry display window**, rail child `display`, searchable) (Windowed and Borderless always;
Fullscreen too while the display is open):

- **Windowed**: the OS title bar, its buttons and resize edges. The bar hides its drag handle and
  Close (the title bar has both).
- **Borderless**: the touch panel's look (the old only mode). The bar's handle moves it;
  invisible resize edges (6 px sides, 8 px corners: no more than the bar's padding, so the
  top-right corner never covers Close; `ResizeEdges.svelte`, `edgeAt`) start the OS resize
  (`startResizeDragging`) with the matching cursor, for a mouse's main button or a pen only.
  The strips take no pointer until a mouse or pen hovers an edge, so a touch there reaches the
  page under it: taps work and the pages swipe from the very edge.
- **Fullscreen**: as before. The frame is kept apart from fullscreen, so leaving it (Esc, F11,
  or a pick) goes back to Windowed or Borderless.

Defaults: a first-ever open (nothing saved) is **Windowed**, so it can be sized with the OS's own
edges before going borderless; a display used before modes existed (a saved size but no frame)
stays **Borderless**. TS `frameFor` and Rust `display::frame_for` hold the same rule. The frame is
remembered in `starorg.telemetry.display.frame` (localStorage, both windows) and passed to
`telemetry_display_open` as `frame`. The first open writes the frame it used (`openFrame`), so a
first-ever user stays Windowed after that open saves its size (a size with no frame would read
as a display from before modes).

Switching (`telemetry_display_mode { mode, saved }`, `display::set_mode`, planned by the pure
`display::mode_plan`): fullscreen on or off with `set_fullscreen`; a frame change live with
`set_decorations` on X11, Windows and macOS. Under Wayland the frame is never changed live: tao
makes a borderless GTK window there with an empty custom title bar (so KWin draws no frame of
its own), and turning decorations on afterwards shows no title bar; a window made decorated and
turned borderless can keep the compositor's frame. So the window is closed and opened again
with the new frame at its size (the saved size if it was fullscreen); the reopen keeps its hold
on the stream (same label; `Reaction::Release` opens it again instead of letting go) and lets go
only if the new window fails, if the old one is still there after 2 s, or if the display is
closed meanwhile (`close` by hand or the main window going cancels the reopen at any point,
even with no window between the old one and the new one: `ReopenPhase`, unit-tested;
`set_mode_on` takes the session so the contract test covers the live and reopen branches). Rust tells both windows the new mode (`DisplayStatus.mode` on the
`telemetry-display` event); the display bar and Settings follow it.

The frame is set from Rust only: the display's capability gains just
`core:window:allow-start-resize-dragging` (no `set-decorations` for the webview).

## Pages

(The paired page's since 2026-12-29; the display window shows a cockpit.)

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

Alerts, History, Events and People, Stats and Recordings stay in the main window. Actions is a
fourth page while it is on: see [Actions page and quick buttons](#actions-page-and-quick-buttons).

## Follow what I'm doing

(Since 2026-12-29 the switch moves the Live telemetry page only and is not in the display's bar any more; `DISPLAY_FOLLOW` and `followActive` are gone. A cockpit on
a display turns its pages by its own rules.)

One switch, **off by default**, stored with the display's settings (localStorage
`starorg.telemetry.display.follow`, `'1'` on; both windows follow it through the `storage`
event): **Follow** in the bar (a `role="switch"`, 44 px, between the tabs and Mute) and
"Follow what I'm doing" on Cockpits > Display settings > What it shows.

- **Context.** `followPage(context, snapshot)` (`src/lib/followPage.ts`) on the stream's
  debounced `telemetry.context`, refined by the latest snapshot: `foot` (on foot, EVA), in a
  seat `quantum` (aligning or traveling), else `mining` or `salvage` (the operator mode), else
  `ground` (ground, gravlev, boat) or `ship`; null (offline, loading, menu, a replay) stays.
- **Mapping** (`src/lib/follow.ts`, `DISPLAY_FOLLOW`, `LIVE_FOLLOW`). The display has three
  pages and the Cockpit is the one for any context: its body is already the vitals on foot and
  the flight and ship in a seat (a ground vehicle included), with the quantum strip while
  traveling; there is no mining or salvage page, so those are the ship's. Every context
  therefore shows **Cockpit**. On the main window the Live telemetry page shows **Now**,
  scrolled to the top so the cockpit is in view; Actions is never a context's page, and
  Missions & stats (the other sidebar page of the same screen) is never switched. The page
  following shows is not saved: the remembered page stays the one you picked.
- **Never mid-interaction** (`followStep`). It acts once per context. A switch waits until the
  window has had no press, key, wheel or touch for `FOLLOW_IDLE_MS` (10 s); a pending one acts
  when that time is up. A page picked by hand (a tab, a swipe, keys, Cockpit > Display
  window's "Page it shows") marks the context that holds as handled: following pauses until the
  context changes. A page just opened takes its first context as handled (it opens where you
  left it), and so does a page shown again in the same mount (Live telemetry after Missions &
  stats: `followShown`). Turning the switch on follows the context at once in the window where
  it was pressed; the other window, told through the `storage` event, acts on the context too
  but keeps its idle wait (`followTurnedOn`), so it never switches mid-interaction.
- **Demo.** The mock takes `?context=foot|ship|ground|quantum|mining|salvage`, or `walk`
  through all six, 15 s each (`CONTEXT_WALK`, longer than the 10 s wait), passed on to the
  display popup with the other mock parameters.

## Touch rules (only inside the display)

All scoped to the display's root, so the main window is unchanged:

- every control at least 44x44 CSS px, at least 8 px between neighbouring controls;
- no text selection, no callout and no context menu on long press;
- nothing needs hover; information shown only in a tooltip (`title`) also shows as text;
- pages scroll by touch (`overflow-y: auto`, vertical overscroll contained), no custom gesture
  code; no drag and drop;
- the shown page is in the Tab order (`tabindex=0`, a 3 px inset focus ring), so arrows and
  Page Up/Down scroll it once focused: WebKitGTK does not focus a scroller by itself;
- reduced motion: tab taps jump instead of scrolling smoothly;
- on Windows a tap never activates the window (`TAP_TAKES_FOCUS` in display.rs, built
  `WS_EX_NOACTIVATE`): the game lets go of the mouse when it stops being the active window. Not
  verified with WebView2 and a real touch panel yet.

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
- **The display starts the stream itself** when it opens with none running (the main window on
  another page, or hidden to the tray), or when a channel turns up later (the game started
  after it opened), with telemetry on: it starts the chosen channel and holds it, as the Live
  screen's own start does (`display.ts displayStartStep`, keyed on primitives, once per
  channel). A stream already running is joined, never restarted (`joinStep`); a Stop in either
  window keeps it stopped (the same channel is not started twice); never during a replay (a
  display opened during one starts once it ends); never on a paired device (`canStart` false).
  Its hold keeps the stream when the main window leaves Live telemetry; closing the display
  releases it (`Destroyed` in Rust as below).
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
- The display has no channel picker: it follows the channel the main window streams (and
  starts that channel itself when nothing streams, above).
  In standby it offers the cockpit's own Start, which (as in the main window) stops and starts
  the stream again for both windows.

## Window lifetime

- Main window closed for real (not hidden to the tray): every display closes too, so the app
  exits as before. Hidden to the tray: the display stays, its hold keeps the stream, tray Quit
  ends both.
- Single instance and deep links still only show the main window.

## Position, size and fullscreen

The app had no window-state pattern (no plugin; the main window is fixed at 1200x780,
centred), so this stays simple:

- The display writes `{ width, height, x, y, fullscreen, monitor }` to its `localStorage`
  (`starorg.telemetry.display.window`, shared by both windows of the origin), debounced 500 ms
  on move, resize and fullscreen changes. The last page is kept too
  (`starorg.telemetry.display.page`), and the frame (`starorg.telemetry.display.frame`, see
  [Window modes](#window-modes)).
- The main window passes it to `telemetry_display_open`. Rust clamps the size and uses the
  position only when it lies on a current monitor; otherwise the window is centred.
- Fullscreen is restored only on the monitor it was on: exactly one current monitor has the
  saved name (on Linux Tauri's name is the monitor's model, so two alike cannot be told apart),
  or, from a display set, the one at the saved place. Off Wayland it moves to that monitor first.
  Never fullscreen on an unidentified monitor: it could cover the game.
- Wayland (KWin and others; `gpu::session_now`, as GTK picks its backend): a client cannot set
  its position, so a windowed or borderless display opens where the desktop puts it; the user
  moves it (Meta+Shift+Arrow, Alt+F3 > Move to Screen, or a KWin window rule on the title).
  Fullscreen can name its output: `set_fullscreen_on_monitor` with a point that lies on that
  monitor alone (`own_point`: with mixed scales the monitors' rectangles in Tauri's px can
  overlap; none, no fullscreen). The protocol makes the output a wish, so `check_landed` watches
  for 3 s and leaves fullscreen if the window is on another monitor. See [linux](../../linux.md).

## Security

- New capability `telemetry-display.json` for the displays' labels only: `core:default` plus
  `core:window:allow-start-dragging`, `core:window:allow-start-resize-dragging` (the borderless
  edges), `core:window:allow-set-fullscreen`, `core:window:allow-close`. The frame is changed
  from Rust (`telemetry_display_mode`), never by a webview permission. `default.json` is unchanged (main keeps `core:default` only). A
  test pins both.
- Zoom is set from Rust; the webview has no zoom permission.
- App switches ([cockpit-controls.md](cockpit-controls.md)): a display may call `app_switches_get` and
  `app_switch_set { id, on }` over a closed list, and still none of the commands behind them
  (`set_relay_settings`, `plugin_set_enabled`, `game_overlay_set`, `overlay_configure`). The answer holds a name,
  a state, a phase (`waiting`, `not_connected`, `failed`: on, and not working) and a short reason: no address,
  password or account. Off is done at once. On is decided per id in `AppSwitch::turning_on` (an exhaustive match, with a
  test over every id): the relay, the stream overlay, the bridge and Dumper's Repo change nothing, always; another
  plugin too, unless the host's record says it ran since the app started. Rust then shows the main window and sends it
  `app-switch-ask`; its question (`SwitchAskDialog.svelte`, the relay's own `RelayStartDialog.svelte`) turns it on.
- Stopping the relay reads no other part: `RelayHost::stop_sharing` writes `enabled` only, over any address.

## Header row

`headers: { default?, by_window? }` in the cockpit layouts file: the id of the panel drawn above every page,
for all displays, and per window (`display`, `display-2`..., `main`, `device`) another one or `null` for none.
Absent: no header, as before. `DesignViewer.svelte` draws it under the page tabs (`HeaderRow.svelte`), never on the
Live telemetry page; the display's own bar stays above it. A panel that is gone is no header
(`lib/designer/headers.ts`). It lies outside the swiped page: a drag on it turns no page, and the page overview
leaves it in sight. A paired device draws it without app switches and values of this PC (`forDevice`), and not at
all when nothing or only a clock is left. A version before 2.3 drops `headers` when it saves the file.

## Tests and checks

- Rust: `display.rs` (`zoom_for` and the same device size at any OS scale, `sanitize` with
  Wayland and twin monitors, `default_size`, the window-event reactions including the main
  window's close closing the display, `frame_for` (first open windowed, an old display
  borderless, old saves still parse), `mode_plan` (live, reopen under Wayland, fullscreen keeps
  the frame) and the status JSON); the mode command over IPC; two-window hold tests over IPC on the mock backend
  (second start keeps the session, release from one keeps streaming, from the last one stops,
  stop is for every window, the display's destruction releases, a replay is not joined and is
  held by the window that plays it, a joiner gets link, context and Game.log at once, the status
  event goes out for start, stop, record, release and configure); command list parity; the
  capability files.
- TypeScript: `tests/display.test.ts` (query, pages, geometry, orientation, `joinStep`, the
  modes (`frameFor`, `modeOf`, `frameOf`, `barFor`), the resize edges and their cursors, never
  by touch, the bar's mode button and its radio group, and source checks:
  the context-menu handler and 44 px rule, the root pick in `main.ts`, the Live screen releasing
  on close, no relay component in the display, the capability files).
- `scripts/render-display.cjs`: headless Chromium against `vite preview` with the mock backend,
  touch on, dark and light, 2560x720 (1707x480 at DPR 1.5), 720x2560, 1920x540 and 1280x360;
  asserts no horizontal overflow, 44 px targets and 8 px gaps, device text size at the Edge
  sizes, no vertical overflow of the cockpit at 2560x720 and 1920x540 in a ship (and how far
  each other page scrolls), the context menu prevented, tabs by tap, by a touch swipe both ways
  and by keys, the shown page focusable, F11 and Esc through the modes and Left/Right on them;
  the three modes at 2560x720 and 1280x360, dark and light (what the bar shows: handle, Close,
  eight resize edges with their cursors only borderless); Settings' mode row; the bar with
  Follow on at 2560x720 and 1280x360, dark and light; `follow-walk` (by name, about a minute)
  walks the mock's contexts and checks the page stays on open, follows an untouched window,
  stays after a page picked by hand and waits 10 s after a touch. Writes PNGs to
  `.tmp/renders/display/` (never committed).
- `tests/followpage.test.ts` (the context's page) and `tests/follow.test.ts` (the switch's
  default, the mappings, `followStep`'s wait, pause and first context, the mock walk read back
  through `followPage`). `scripts/render-screens.cjs` `cockpit-display-follow` (the switch on
  Cockpits > Display settings) and `cockpit-live-follow` (the Live page from Actions back to Now
  as the walk takes a seat).

- Several displays: `display.rs` (`slots_are_one_to_six…`, `a_monitors_own_point…`, `sanitize`
  with `on`), three-window holds, one display's command naming another, the reopen of one leaving
  the others alone and the main window's close ending all over IPC (`tests_telemetry.rs`), the
  guard for each label (`commands.rs`); `tests/displaysets.test.ts` (hostile input, limits, a
  monitor that is gone, the button), `tests/display.test.ts` (labels, keys), `tests/soundplan.test.ts`
  (exactly one window plays, every mix of open displays).
- Wayland fullscreen, checked 2026-12-24 with the real `display::open` / `place` in a nested, isolated
  KWin 6.8.4 with two virtual outputs (not a test in the repo): each output, windowed and borderless
  frame, focused and not, three displays at once and two swapping places; both outputs at 100 %, one
  at 150 % and one at 200 %. Each time KWin's own window list had the display fullscreen on the output
  asked for. Not checked: real monitors, GNOME and other desktops (there `check_landed` is the guard).

## Not verified here

Real Edge hardware, real touch input (WebKitGTK touch scrolling, long press, touch drag of a
borderless window on Wayland), Windows (WebView2), and resizing a borderless window by touch.
The window modes in a real window: the live `set_decorations` switch on X11 and Windows, the
reopen under Wayland (KWin, GNOME), and `startResizeDragging` from the edges on each (the renders
run in a browser, where there is no frame).
"Follow what I'm doing" against the real game: the contexts the game reports (a ground
vehicle's `vehicle_type`, the mining and salvage operator modes, quantum aligning) and how often
they change in play; checked only on the mock's context walk.

## Actions page and quick buttons

Owner ask 2026-12-21: "telemetry display also needs buttons for actions and such". Built on
`feat/lan-actions` with LAN view stage 5, local, uncommitted. Since 2026-12-29 `ActionsPad.svelte` is the paired
page's Actions tab only: the display has the keys of its cockpit, and "Page choice" and "Follow" below are gone. The
quick buttons in the bar stay.

- **One Actions page for both places.** `ActionsPad.svelte` (components/telemetry/display) is
  the display window's Actions page and the LAN view paired page's Actions tab (it replaces
  `RemoteActions.svelte`). A `transport` prop (lib/actionsPad.ts) says where a press goes:
  `localPad(telemetryApi)` (display window: the app's own `actions` and `trigger` commands, as
  the Live Actions tab calls them; one tap one press, `hold_ms` null) or `remotePad(api)` (a
  paired device: the signed LAN API; no confirmation is ever sent). Big touch buttons grouped by
  category (`groupActions`), Sent / Not sent on the button for 1.5 s, the reason below; while a
  press waits the buttons refuse taps (`aria-disabled`, not `disabled`, so the pressed button
  keeps keyboard focus; focus also goes back to it after the dialog). A confirmation pressed
  after actions went off says so in the status line (nothing is sent). On a short window
  (`max-height: 520px`, the 1280x360 panel) the heading is screen reader only and the intro
  line goes, so more buttons fit.
- **Gate.** `gameActionsOn(settings)` ("Allow game actions": Live telemetry on and "Metrics +
  actions") is the function the Live telemetry screen's Actions tab now reads too, and both
  press through the same `telemetry_trigger` command and its Rust gate. The display page is
  stricter than the tab: `localReady` adds a stream connected to the game (not stopped, not a
  replay), in the order of lan/actions.rs `readiness`; the tab keeps letting a press through to
  the Rust gate while stopped. Not ready: the reason only (`padReadyText`, words for the main
  window locally, for the PC on a device), no button. The Rust gate behind the commands is
  unchanged.
- **Dangerous actions.** Local: red, "Asks first", and the Actions tab's own dialog every time
  (`needsConfirm`, `dangerConfirm` shared with ActionsPanel.svelte); a `needs_confirm` refusal
  also opens it. Remote: unchanged, `pc_only` (named, never offered, refused by the PC).
- **Page choice.** `ALL_DISPLAY_PAGES` = Cockpit, Missions, Session, Actions; `pagesFor(on)`
  drives the bar's tabs, the swipe strip (`DisplayPages` `order`), `stepPage` / `pageAt` and
  `parsePage`. "Actions page" on Cockpits > Display settings > What it shows (localStorage
  `starorg.telemetry.display.actionsPage`, '1' / '0', both windows through `storage`); while on,
  Actions is also in "Page it shows". Default (`actionsPageOn`): on for everyone, whether the
  display was used before or not (the owner's call, 2026-12-21: the display should have its
  actions without a switch to find first); only the switch writes the key. Turned off while shown: the display goes back to Cockpit
  (`pageWithActions`); the saved page is kept, so a saved Actions page opens again once it is
  back on. The paired page keeps its own tab list.
- **Follow.** `followActive(page)` is `useFollow`'s `active`: the Actions page pauses following
  until it is left; shown again, the context then is taken as it is (`followShown`), so it
  never switches away from buttons being pressed. `DISPLAY_FOLLOW` never names Actions.
  `useFollow`'s look is the pure `followLook` (lib/follow.ts), walked by the tests.
- **Quick buttons in the bar** (display window only, `ShellBar.toggle` is null on the paired
  page): the existing **Mute sounds** (`SoundMuteButton`, only with "In app + sound") and
  **Start telemetry** / **Stop telemetry** (`telemetryToggle`, the cockpit's own choice: Start,
  the cockpit's `startFresh`, whenever the cockpit hero offers it (`offersStart`: no stream, or
  a stream set but not reading such as a build it cannot read), else Stop, `telemetry.stop`
  for both windows; none in a replay or with Live telemetry off; disabled without a 5.0
  channel, the reason "No 5.0 channel to start" next to it and in its `aria-describedby`).
  The toggle sits after Follow and Mute, away from the page tabs, with a stop-circle icon (a
  bare square read as a checkbox). Under 560 px of bar (upright) Mute shows the icon only and
  Start / Stop a short word (Start, Stop); each keeps its full accessible name. RemoteBar has
  neither. A stream that ends (any window's Stop) pins the channel it was on while none is
  picked (`pinStep` in the telemetry store), so the main window's Live screen does not start
  another channel after the display's Stop; a stream started on another channel lets that pin
  go.
- **Capabilities.** The `telemetry-display` capability still lists core window permissions
  only. Tauri grants this app's commands to every window alike (no `AppManifest` command list),
  so Rust now refuses every app command from the display's label except the ones it needs
  (`display::guard` around the invoke handler; the list is `src-tauri/display-commands.json`:
  `get_settings`, the telemetry status, start, stop and release, the display status and mode,
  the passphrase field, `telemetry_actions` and `telemetry_trigger`, the alerts view, mute and
  sound files, the missions, sessions and usage reads, and since 2.1 `open_lab`, which opens only
  StarOrg Lab pages Rust builds from plain ids). Script in the display cannot reach
  LAN pairing or devices, settings, the store or any other command (`invalid`, nothing runs).
  Pinned by display.rs tests (the list, every name a real command), an IPC test from a window
  labelled `telemetry-display` (commands.rs), `tests/actionspad.test.ts`, and the display
  renders (the mock records every command the window calls; one not on the list fails).
- **Tests.** `tests/actionspad.test.ts` (both transports, the gate states, the dangerous
  confirmation, the paired page never reaching `localPad`, `actionsPageOn` for new and existing
  users, the page lists, `followActive`, `telemetryToggle` and the bar's compact labels, the
  capability); `tests/display.test.ts` and `tests/lanremote.test.ts` updated.
  `render-display.cjs actions`: every size (incl. 1280x360 and the 720x2560 portrait panel),
  dark and light, ready (`&telemetry=triggers`) and game actions off (`&telemetry=on`), touch
  checks, the bar's Stop, and the dialog on a tap of a red action at 2560x720.
- **Not verified here:** presses against the real game from the display window, the dialog by
  touch on the real panel.

## Since: the Cockpit group

The sidebar's Cockpit group ([cockpit-group](cockpit-group.md)) adds the pages Missions & stats, Sharing and Display window; its ownership table says which settings are shown where (the same components, no copies). Settings' "Open relay settings" now opens Cockpit > Sharing; the relay join dialog still opens the drawer on Live telemetry.
