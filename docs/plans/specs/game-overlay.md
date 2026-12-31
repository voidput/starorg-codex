---
title: "2.2 game overlay: one of your overlays over the running game"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
---

# 2.2 game overlay: one of your overlays over the running game

Owner ask (2026-12-26): "how do I open the overlay?" One switch shows an
[overlay design](overlay-designer.md) over the game: see-through, on top, never focused, every
click and key goes on to the game, not in the taskbar. **Nothing is injected, and no game memory or
picture is read.** One exception to "every click and key", and only while the player's own button
has it on: [Arrange on screen](#arrange-on-screen).

Tracking issue: [#179](https://github.com/voidput/starorg-codex/issues/179). Branch
`feat/game-overlay`. Release 2.2.

**Built:** the window and its backend (part A of the [work split](#work-split)), and the page, its settings,
**Show in game** and the guides (part B). `scripts/game-overlay-proof.py` runs it in an off-screen
KWin 6.8; its `pictures` runs the app's own built pages. The packages' share is written; the AppImage
is not built yet. The proof hides the graphics card: KWin then gives each window one frame, so the
proof asks for the next ones itself, and a moving picture on a real desktop is not proven. It fails
when a part is not in its picture. Every mode of it passes with gtk-layer-shell 0.10.1 and with the KWin
rule (2026-12-26). The owner saw the overlay over the real game on their NVIDIA card that day. Not
run: gtk-layer-shell 0.7. Never tried: Windows, X11, GNOME.

**[Arrange on screen](#arrange-on-screen):** built, host and page together. `scripts/game-overlay-proof.py`
passes in the off-screen KWin with the layer shell and with the KWin rule: `arrange` (a stand-in page:
every way it ends, a save answered after the end, a monitor that goes, a killed page, a page and a host
that hang) and `arrange-page` (the app's own built
pages: its button, a drag with the pointer, Save, Esc and continue, Save as a copy, Cancel, Stop
arranging, and what the app saved). `app/scripts/render-arrange.cjs` tries the bar's other answers
against the mock in a headless Chromium. Not tried: a real desktop or game, Windows, X11.

**[Build on screen](#build-on-screen)** (2026-12-26): Arrange on screen renamed, with a parts drawer,
an inspector and Open in editor.

**Parts that need something** (2026-12-26): the parts drawer, the editor's Parts list and the
ready-made overlays leave out what cannot work now: party parts outside a relay room, Navigation
parts and the ready-made Navigation with Navigation off. One foot line says when they come; parts
already placed stay. Details: [overlay-designer.md, "Parts that need something"](overlay-designer.md#parts-that-need-something).

## Decisions

1. **Its own transport**: Tauri commands and events. It works with the Stream overlay switch off,
   opens no port, and its page is not counted as an OBS page.
2. **No second copy.** Rules, page logic and the allowlist stay in `designer/overlay_design.rs`; the
   drawing moves out of `DesignOverlayApp.svelte` into one component both pages use.
3. **Team parts show here** (party, fleet, target, help): it is the player's own screen. They stay
   out of every OBS design page and LAN screen. Need help shows calls and has no key.
4. **View only.** Buttons are lamps. The window can call two commands, neither sends anything.
   It takes the pointer and keys only in [Arrange on screen](#arrange-on-screen), where three more
   commands are open to it; none of them saves, presses or sends anything by itself.
5. **No sound**, whatever the design's switch says. **CrimeStat** is this window's own choice, off.
6. **Not a plugin of its own in this step**: one switch, like the Stream overlay, and it needs Live
   telemetry on. This replaces `tools.starorg.game-overlay` in the
   [navigation spec](nav-game-overlay.md#shape-two-built-in-plugins) until there is a second reason.
7. **A ready-made overlay is used as today**: **Use this** copies it into one of the eight places.
   Rust serves saved designs only.
8. **No key grabbing.** Show and hide come by `--overlay` (below).

## Who owns what

One owner: `game_overlay::Host` in the app's state, with one thread (`starorg-game-overlay`). Every
change is a message to it: a command, the flag, a tick, a page gone. It alone builds, places,
shows, hides and closes the `Surface`, and it alone writes `[game_overlay]`.

Each round it reads the inputs, asks the pure `plan(&Inputs) -> Want`, and makes the window match.
`Want` is `Show(Place)` or `Nothing(Reason)`.

| Input | From | How often |
|---|---|---|
| Settings | `[game_overlay]` | on change |
| What this desktop can do | `supported()` | at start, on a monitor change, after the rule button |
| Game runs; its process id | `starorg_core::running::scan()`, any `Exe::Game` | every 3 s while the switch is on |
| Game in front | Windows: the foreground window's process id; Linux: the window KWin reports active (KDE Plasma, Wayland), else the X window the window manager names active ([Game in front on Linux](#game-in-front-on-linux)); the overlay's own window counts as the program before it | every 250 ms while the game runs and the switch is on |
| Monitors, and which is the main one | `main_monitor::now` ([below](#the-main-monitor)) | every 3 s while the switch is on |
| The design, the view, values | the feed (below) | at most every 250 ms |
| Hidden by the player | the flag or the page's button; not saved | on change |

### Window life

| Event | What happens |
|---|---|
| Switch on, game not running | No window. The stream is asked for (below) |
| Game starts | Window built hidden, page loads, shown once the page said `ready` and a part shows |
| Nothing to show (no part by rule, no live alert card) | Hidden 400 ms later, so a fade can end. No surface while hidden |
| Game not in front | Hidden once another window was in front for 250 ms (`FRONT_HOLD_MS`; the next look, so 250 to 500 ms); shown again at the next look when the game is. Only after the game's own window was once seen in front in this run |
| `--overlay hide` / `toggle`, or **Hide now** | Hidden; the status says so. Cleared when the game stops and when the switch is turned on. Does nothing while the game is not running; during a Preview, `hide` and `toggle` end it |
| Game stops | Window closed (its web process ends). Hidden-by-player cleared |
| **Preview** | As if the game ran for 20 s, with the made-up values (`sample_values`), then as before. Hidden-by-player and "in front" do not count |
| Design edited | `config` to the page; the place worked out again |
| The designs file is damaged or a newer version's | What was read stays, and the choice too |
| Design deleted, or its place now empty | `design` cleared in the settings, window closed, reason `no-design` |
| Page shown changes, settings change | New place: **hide, place, tell the page, show**, in that order, always |
| Monitor unplugged or changed | The same, also when it is back within a moment and the list looks as before (GDK's `monitor-added` and `monitor-removed`). A chosen monitor that is gone: the primary one, and the page says so |
| The desktop closes the window (gtk-layer-shell before 0.10 does, as its monitor goes), or it cannot be placed | Window closed and opened again after 1 s, twice as long each time while that goes on, 32 s at most; counting again after a calm minute. Pure: `settle(lost, now)`. Not counted as a page that ended |
| A fault in the host's own thread | Window closed; the app says to restart it |
| The page's web process ends by itself | Window closed. Opened again after 2 s, then 10 s. The third end inside 10 minutes stops it (a page that has not said `ready` after 30 s counts as ended): reason `page-failed`, until **Try again**, the switch or a restart. Pure: `retry(ends, now)`. Windows reports no such end yet |
| Switch off | Window closed |
| Main window closed for real, app exit | Window closed first (`display::Reaction::CloseDisplays`, `RunEvent::Exit`), thread joined. It never keeps the app alive |
| Main window in the tray | Nothing: the overlay goes on |

Built on the host's thread, never in a synchronous command (Windows deadlocks there). The builder
takes `display::WEBVIEW_BROWSER_ARGS`, as every window must on Windows. There the window is shown and
hidden with `SetWindowPos` and `SWP_NOACTIVATE`: tao's own way may take the focus. Not tried yet.

### Game in front on Linux

Owner ask (2.2): "only work over the game, not if I have another window over the game".

- **KDE Plasma (Wayland) first: KWin's script.** On the owner's desktop the game runs under a
  Wayland Wine (`lug-wine-tkg-wayland`): a native Wayland window the X server never sees
  (`_NET_CLIENT_LIST` lists only XWayland clients; `_NET_ACTIVE_WINDOW` names KWin's stand-in
  0x200000, a window with no pid and no class). So with `WAYLAND_DISPLAY` set and `org.kde.KWin` on
  the session bus, `front/kwin.rs` loads a script into KWin over D-Bus while the game runs and the
  switch is on (`org.kde.kwin.Scripting.loadScript(file, "starorg-codex-front")`, then
  `/Scripting/Script<id>` `org.kde.kwin.Script.run`; names read off KWin 6.8's introspection). On
  `workspace.windowActivated` and once at load it calls the app's own unique bus name
  (`tools.starorg.codex.Front.Active`) with the window's `pid`, `resourceClass`, `resourceName`,
  `desktopFileName`, and whether it is the overlay's own window (the app's pid and the overlay's
  title; the title itself is never sent). The `dbus` crate the app already links (libdbus) carries
  it: no new crate. The script file is `$XDG_RUNTIME_DIR/starorg-codex-front-<pid>.js` (outside an
  AppImage's mount, readable by KWin); nothing goes into KWin's scripts folder, `kwinrc` or
  `kwinrulesrc`, and there is no prompt. It is unloaded and its file removed when the watch ends
  (the game ended, the switch off, the app quit). A killed app leaves it loaded but harmless (unique
  bus names are never given again, so its calls go nowhere); the next start unloads it, off the
  start-up path, and before loading its own. No KWin, D-Bus refused, a failed load, or no report
  within 1 s: the X server is read instead (below), and KWin is tried again after 10 s.
- **Elsewhere: the X server.** The game under Proton is an X window, on a Wayland desktop an
  XWayland one. The window manager names the X window with the focus in `_NET_ACTIVE_WINDOW` on the
  root (EWMH); KWin names none (0, or its stand-in without pid or class) while a Wayland window has
  the focus. `front/x11.rs` speaks that much of the X protocol itself over the local socket
  (`DISPLAY`, the `MIT-MAGIC-COOKIE-1` of `XAUTHORITY`): no new crate, no Xlib (its error handler is
  process wide). Every read has a 300 ms deadline. It subscribes to the root's property changes and
  reads the window again only after `_NET_ACTIVE_WINDOW` changed; otherwise a look is one
  non-blocking read. The connection is open only while the game runs and the switch is on; a lost or
  refused one is tried again after 10 s. `STARORG_FRONT_ROUTE=x11` skips KWin (the nested proof).
- **The game's window.** `_NET_WM_PID` is the pid of the Wine process of `StarCitizen.exe`, which
  `starorg_core::running::scan` finds by its command line; or, where pids do not match (a sandboxed
  Steam in its own pid namespace), `WM_CLASS` is `starcitizen.exe` (what Wine names a window of that
  exe; any case). From KWin: the pid, or `resourceClass`/`resourceName`/`desktopFileName` is
  `starcitizen.exe` or `starcitizen` (a Wayland Wine's app id; any case). Not yet seen on the
  owner's desktop what that Wine reports: the pid match covers it either way, since KWin takes it
  from the Wayland socket. The RSI Launcher (`rsi launcher.exe`), a browser, Steam: other windows.
  The overlay's own window counts as the window before it (KWin: the app's pid with the overlay's
  title; X: any window of the app's process); KWin also tells the app's main window apart, which is
  another window. No X window active, or KWin's stand-in: a Wayland window has the focus, so
  another window. The overlay on a Wayland desktop
  (layer shell or the KWin rule) is a Wayland surface that never takes the focus outside Arrange on
  screen, and Arrange returns before this is looked at.
- **When it cannot be told.** No KWin route, and no `DISPLAY`, no EWMH window manager, the
  connection refused:
  `can_front` is false, the switch is not offered and the page says "Cannot tell on this desktop
  which window is in front; the overlay stays visible while the game runs". A game whose window is
  never seen in front (a native Wayland game off KDE, gamescope, a desktop that does not name
  XWayland's focus) never hides the overlay: it hides only after the game was seen in front once in this run.
- **Hold.** 250 ms of another window in front before it goes (`FRONT_HOLD_MS`, both systems): focus
  that passes through a notification, the Steam overlay or the game's splash does not make it
  flicker. Back in front shows it at the next look.
- **Other monitors.** Not told apart: a focused window on another monitor hides it too. KWin's
  script could send the window's output, but the overlay's monitor is known by tao's monitor name,
  which is not KWin's output name, and the layer-shell overlay is never activated, so its output
  would have to be looked up in KWin as well; off KDE a Wayland window's place cannot be read at all.
  Not done; the script sends no output. A second setting would do what the switch does. The switch
  (default on) is the way out.
- **Privacy.** The script sends only to the app's own bus name, and the app keeps only game /
  its overlay / other: no title, no class, no pid is stored or logged.
- **Tried.** The X protocol client is tested against a stand-in server (setup, atoms, events,
  a refused read, a silent server, KWin's stand-in window). The KWin route is tested against a
  stand-in KWin on a private `dbus-daemon` (load, run, reports, a stale one unloaded first, ours
  unloaded with the watch, no KWin, a KWin that never reports). `scripts/game-overlay-proof.py front`
  proves both in a nested KWin with XWayland (a native Wayland stand-in with the app id
  `starcitizen.exe` and an X one with Wine's class; KWin's script, and the X server alone; a Wayland
  and an X window over it, a moment's focus, the switch off, no script or file left after quit) and
  prints what the X root reports; it needs the game not running. Not run yet (the game was
  running).

The stream: while the plan's only missing thing is the game (or it shows), the host counts as a
background reader in `background_wanted`, like the Stream overlay, and calls
`telemetry_bridge_sync` when that changes.

## The feed

`overlay/designs.rs` `pump` sends `config`, `view`, `values` and `alert` per page. That per-page
step moves into one type both hosts use (`designs::PageState::step`, giving named JSON messages);
the server wraps them as server-sent events, the host as Tauri events.

What differs for the window, all set by the host before `serve`:

| | OBS design page | Game overlay |
|---|---|---|
| Team parts | never (`read` sets `teammates: false`) | `privacy.teammates = true`; `serve` projects with `project_panel_with(.., privacy.teammates)` |
| CrimeStat | the design's switch | `[game_overlay] crime_stat` |
| Sound | the design's switch | `sound = false`; no sound code on the page |
| Values | `telemetry_signals_served` | the same; identity signals never |
| Made-up values | the server's Sample data | only during Preview |

The document is read as there: when the page opens and every 2 s after, projected again only when
it changed. Rate: 250 ms at most (`VALUES_INTERVAL`), and nothing is sent while nothing changed,
except `beat` every second while shown. No feed runs without a window.

**Teammates** never pass through the feed. The page reads them with `relay_team` at each
`relay-team` event (`stores/team.svelte.ts`), only while a team part is on the design. Memory
only; never logged, saved or sent on.

## Contract between backend and page

### Settings: `config.toml` `[game_overlay]`

| Key | Default | Values |
|---|---|---|
| `enabled` | `false` | |
| `design` | none | `overlay-1` to `overlay-8` |
| `monitor_name`, `monitor_x`, `monitor_y` | none: the [main monitor](#the-main-monitor) | name and origin in physical px, as `display::MonitorAt` |
| `scale` | `1.0` | 0.25 to 2.0 |
| `opacity` | `1.0` | 0.2 to 1.0 |
| `fit` | `"keep"` | `"keep"`, `"spread"` |
| `anchor` | `"center"` | `top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right` |
| `crime_stat` | `false` | |
| `front_only` | `true` | used where the system can tell |

Defaults are stored as no key; a mistyped value is its default (as `overlay_prefs`).

### Commands of the main window

Refused from every display and from the overlay window.

| Command | Does |
|---|---|
| `game_overlay_status()` | `GameOverlayStatus` |
| `game_overlay_set(patch)` | Saves the given keys, answers the status |
| `game_overlay_preview()` | Starts or restarts the 20 s |
| `game_overlay_hide({ hidden })` | The same as the flag |
| `game_overlay_retry()` | After `page-failed` |
| `game_overlay_rule({ install })` | KDE: writes or removes our rule. Only ever from the player's button |

Monitors come from the existing `telemetry_display_monitors`.

```text
GameOverlayStatus {
  prefs,                      // the table above
  state: "off" | "waiting" | "shown" | "preview",
  reason: null | Reason,      // why nothing shows; null while shown
  route: null | "layer-shell" | "kwin-rule" | "plain",
  can_front: bool,            // this system can tell whether the game is in front
  rule_installed: null | bool,// KDE without the library only
  monitor_missing: bool,      // the chosen one is not there
  preview_left_s: null | number,
  command: string,            // the line to bind, with this install's own path
  error: null | string
}
```

Event `game-overlay-status` to every window, on each change. It holds no value from the game.

### The overlay window

Label `game-overlay`, page `game-overlay.html` (a Vite entry of its own). Capability
`game-overlay.json`: listen and unlisten only. Allowlist `game-overlay-commands.json`, checked by
`display::guard` for that label as `display_may_call` does for a display:

- `game_overlay_ready`: the page listens, then calls this; the host answers with `hello` and `place`.
  So no message is lost before the page listens.
- `relay_team`

The page is at most 200 KB gzip with every kind of part, look and instrument style in it, so each
part draws in the first frame and nothing is loaded later. It imports nothing of the app's own pages:
Vite keeps, of a module several pages share, all that any of them uses, so what both need has a small
module of its own (`lib/actionNames.ts`, `lib/telemetryFormat.ts`, `lib/overlay/arcs.ts`,
`lib/designer/screenShape.ts` and others). `gameoverlaypage.test.ts` names an import that breaks this.

Not `relay_need_help`, not `telemetry_trigger`, not `get_settings`. A second list in that file,
`arranging`, counts only while [Arrange on screen](#arrange-on-screen) is on.

Event `game-overlay-page`, sent to that label only, `{ kind, data }`:

| `kind` | `data` |
|---|---|
| `hello` | `{ v: 1, design }`, the config as `serve` makes it |
| `config` | the config, when the design changed |
| `place` | `{ page, w, h, k, opacity, parts: { <part id>: [x, y] } }` |
| `view` | `{ page, parts, link, values }` |
| `values` | `{ values }` |
| `alert` | a card, never with `sound` |
| `beat` | `{}` |
| `gone` | `{}`: draw nothing |

`fixtures/game-overlay-page.json` holds one of each; a Rust test writes them and a node test reads
them through `designPage`.

## Scale and place

Pure, in `game_overlay/fit.rs`; Rust is the only side that does this sum. All in logical px
(`Area::of`). Monitor `mw` x `mh`, canvas `dw` x `dh`, a part at `x, y, w, h` as parts of the canvas.

```text
k      = min(mw / dw, mh / dh) * scale, lowered until the largest part fits the room
room   = keep:   min(dw*k, mw) x min(dh*k, mh), put on the monitor by anchor
         spread: the whole monitor
f      = x / (1 - w)            // 0 at the left edge, 1 at the right; 0.5 when w is 1
left   = room.x + f * (room.w - w*dw*k)       // top the same way
size   = w*dw*k x h*dh*k
```

- The aspect is kept: one `k` for both ways, nothing is stretched. Type and effects scale with it.
- A part's own size (`scale` in the design, [overlay-designer.md](overlay-designer.md) decision 7)
  is drawn inside its box by the page; `fit.rs` places boxes and does not read it. On screen a
  part's type is `overlayScale * scale * k`: the overlay-wide Size setting and a part's own size
  multiply.
- **Keep** gives the design's own places. **Spread** keeps each part's size and its distance from
  the nearest edges, so corner parts reach the corners of a wider screen. Two parts that did not
  overlap do not, up to `scale` 1; larger, they can meet.
- Owner's monitor: 4096 x 1728 at 1.25 is 3277 x 1382. A 1920 x 1080 design: `k` 1.28, room
  2457 x 1382, 410 px free on each side when centred.

**The surface** is the box around all parts of the page shown (not only those showing now, so a
part coming and going moves nothing), 8 px wider on each side, whole px, cut to the monitor.
`place.parts` are counted from the box's corner; the page puts each part there, scaled by `k`
from its upper left.

- A full surface here is 4096 x 1728 real px, about 28 MB a picture. A strip along one edge is a
  small part of that. Four corners still give the whole room: one surface each would be a later
  step, if a frame-rate check asks for it.
- **KWin rule route: the room, one fixed size.** Each move there is a file write and a KWin
  reconfigure, and KWin 6.8 grows a window about its middle (GameHail, `docs/ui.md`).
- Any surface over a fullscreen game stops the desktop from handing the game's picture straight to
  the screen. So: no surface whenever nothing shows.
- Nothing of a panel moves without end here: a danger banner's breath, a moving key's stripes and a
  new call's blinking edge stand still (`gameoverlaypage.test.ts` finds a new one).
- The page draws only on a message, a card running out, the feed going quiet (one timeout, set
  again by each message), or a team clock tick while a team part shows. The stream page's 500 ms
  timer is not used here, and there is no animation loop.

## The main monitor

GDK names no primary monitor under Wayland, and counts a scale of 1.25 as 2. So `main_monitor.rs`
asks the compositor itself: a short connection to the Wayland socket (no window, no process, under
1 ms on the owner's PC, 300 ms at most) reads `kde_output_order_v1`, whose first output is the
primary, and each output's place and mode. When it does not answer in time, its last answer still
holds, so a busy moment does not move the overlay. The first that answers counts:

1. the window system's own primary (X11, Windows);
2. the first output of KDE's order that is there;
3. the largest landscape monitor; without one, the largest.

The display windows use the same answer (their list, and the size of a first open). A monitor's
size is shown to the player in its real pixels (`pixel_width`, `pixel_height`); GTK's rectangle
stays what places are matched by. Not asked: XWayland's primary (it can start XWayland) and
kscreen over D-Bus (KDE only as well, and heavier).

## Where the player finds it

1. **Sidebar, Overlays & screens: "Game overlay"**, between Designer and Stream overlay, while Live
   telemetry is on; switched off it stays listed and says "off"
   ([Sidebar groups by task](cockpit-group.md)). Also by a link on the Stream overlay page.
   Experimental badge.
2. **Designer > Overlays**: **Show in game** on each of the player's overlays and in the overlay editor, which saves
   first (chooses it, turns the
   switch on, starts a Preview).
3. Live telemetry's quick settings: the switch. Settings search and Ctrl+K: "overlay in game",
   "open overlay", "HUD over the game".

The page, top to bottom: the switch **Show over the game** with the status line; **Preview** and
**Hide now** / **Show again**; the design (the player's overlays as cards, or "Use a ready-made
one"); monitor; size; opacity; "On a wider or taller screen" (a picture of the monitor with the
overlay in it, Keep the overlay's shape / Spread to the screen's edges, the place clicked in the
picture; one line instead when the canvas has the monitor's shape); CrimeStat;
"Only while the game is in front" (where it can be told; elsewhere "Cannot tell on this desktop which window is in front; the overlay stays visible while the game runs");
the command to bind; on Linux, what this desktop does.

Under the switch, always: "A screen capture of this monitor shows this window, teammates and
CrimeStat included. A game capture does not."

### Status texts

| Reason | Text |
|---|---|
| `off` | Off |
| `telemetry-off` | Live telemetry is off. Turn it on first. (With it off the whole page is one line with the button, as every Cockpit page.) |
| `no-design` | No overlay chosen. Pick one below. |
| `library-missing`, not KDE | This desktop needs gtk-layer-shell. Install `gtk-layer-shell` (Arch, Fedora) or `libgtk-layer-shell0` (Debian, Ubuntu). |
| `library-missing` or `library-too-old`, KDE | The same, and: "Or let KWin keep the window on top" (the rule card) |
| `library-too-old`, not KDE | gtk-layer-shell is older than 0.6. Update it. |
| `desktop-cannot` | This desktop cannot put a window over a fullscreen game. Use a phone, a second screen or OBS. |
| `game-not-running` | Waiting for the game. Preview shows it now. |
| `game-not-in-front` | Another window is in front of the game. It comes back with the game. |
| `opening` | Opening. |
| `hidden` | Hidden by you. Show again, or run the command. |
| `nothing-to-show` | On. No part of this overlay shows right now. |
| `page-failed` | The overlay's page stopped three times. The app is fine. Try again. |
| `error` | Could not open the window: (the text) |
| `stopped` | The game overlay stopped because of a fault. Restart the app to bring it back. (No Try again; the tray item is greyed out.) |

Shown: "Showing (name) on (monitor)". The game in exclusive full screen may hide it on Windows:
the page says to use borderless.

### The KWin rule card (KDE without the library)

Says what it does before the button: "Adds one rule, `starorg-codex-overlay`, to your KWin window
rules and its name to their order, then asks KWin to read them. KWin tidies that file when it
reads it and drops rules that force nothing. Nothing is added
unless you press the button. Once it is there, the app keeps the place and size in it right when you
change the monitor, the size or the overlay. **Remove** takes ours out again." So Install and Remove, and
`kwin_rule::update` as the window is placed, which moves a rule that is there and never adds one. Tests and the proof use a throwaway `XDG_CONFIG_HOME`.

## `--overlay`

`starorg-codex-app --overlay toggle | show | hide`, exactly these three arguments.

- `deeplink::classify` gives `Launch::Overlay(..)`; `on_second_instance` hands it to the host. The
  main window is not shown or raised.
- It sets hidden-by-player. With the switch off it does nothing: the flag is not consent.
- App not running: it starts as with `--minimized`, in the tray or minimized, so nothing opens over the
  game. `hide` also hides the overlay of the game that runs; `toggle` and `show` do nothing more.
- The page shows the line with this install's path (the AppImage's own) and **Copy**, and how to
  bind it: a desktop shortcut that runs a command, or a Stream Deck key.

### The tray menu

The tray icon (`tray.rs`) also exists while the switch is on, with the three window switches
off: then it hides nothing, closing still quits (`close_hides` and `minimize_hides` read their
own switches). Its menu: Show StarOrg Codex, a check item **Game overlay**, Quit.

- The item calls `deeplink::to_overlay(Switch::Toggle)`, the path of `--overlay toggle`.
- Its state follows every status the host publishes (`Desk::status` → `tray::overlay_status`):
  ticked unless hidden by the player; disabled as "Game overlay (waiting for the game)" while the
  game is not running, and as "Game overlay (off in the app)" with the switch off. The tray never
  turns the switch on. The switch turned on or off adds or removes the icon; a window in sight
  stays where it is.
- The item is changed in place (`set_text`, `set_enabled`, `set_checked`). A Linux AppIndicator
  menu is a GTK menu sent over D-Bus: a change shows the next time it opens.
- The stream overlay gets no item: its socket is the player's choice to share on the network,
  made in the app, and pausing it from the tray would stop OBS in the middle of a stream with
  nothing on screen to say so.

A key of its own: [global keys](hotkeys.md).

## Arrange on screen

Owner ask (2026-12-26): place the parts where they are seen, over the game. A button, **Arrange on
screen**, on the overlay's card (Designer > Overlays), in the overlay editor and on the Game overlay
page. The overlay stays on its monitor and becomes editable in place; a small bar saves or cancels.
Two builders work from this section at the same time: **host** (Rust, branch
`feat/game-overlay`) and **page** (Svelte and TypeScript, branch `feat/overlay-arrange-page`).
`fixtures/game-overlay-arrange.json` holds one of every message, request and status below, and the
canvas cases: both sides test against it and neither changes it alone.

### Rules

1. **Only the player starts it: the button in the main window, or their own [global key](hotkeys.md)**
   (owner, 2026-12-30). Not `--overlay`, a setting, a link, the LAN, the bridge, MCP or a relay message. `--overlay hide` and `toggle` end it.
2. **Outside it nothing changed**: the input region is empty, the two commands are the only ones.
3. **Click-through comes back first**, before anything that can fail, by the host and without the
   page's help.
4. **The overlay window never saves.** It hands a design to the host, the host hands it to the main
   window, and that saves it through the designer's store as the editor does.
5. Made-up values and teammates only: no feed, no `relay_team`, no sound while arranging.
6. **Nothing of the live overlay is drawn in the window while arranging** (`showsLive` in
   `gameOverlayPage.ts`): `placedParts` gives none, cards are dropped, no team feed is held, and the
   page's live layer is `display: none`, also a part still on its way out. Fixed 2026-12-26 after the
   owner saw the live parts under the arranging copies: the host's `gone` before `arrange` reaches a
   hidden window, whose clock stands in WebKitGTK, so the parts' fade-out had not run when arranging
   showed; the outro also threw (it read the design that `gone` had just dropped,
   `DesignOverlayView.svelte` now keeps the last one for it). The proofs missed it: their mock sent
   `arrange` with no live overlay before it, and their browser forces reduced motion (no outro).
   `render-arrange.cjs` `live-under` plays the host's order with motion on and every animation held.
7. **A corner scales, a side sizes** (2026-12-26). A corner drag changes the box and the part's own
   size together, shape kept; a side, or Shift on a corner, the box alone. The picked part's frame
   says `X Y W H` and the size in percent; the bar's **Size** - and + (44 px each, labelled
   Smaller and Larger) step it by 5 % around the part's middle, one undo step a press.
   `render-arrange.cjs` `scale` drags a corner to 150 % and steps to 60 %, and checks the type
   grew and shrank by the same factor.

### Who owns it

The host's one thread, as everything else: `Engine.arrange: Option<Arrange>`, its pure part in a new
`game_overlay/arrange.rs`. It counts as a Preview for `plan` (needs neither switch, game nor Live
telemetry; "hidden" and "in front" do not count). The page owns the edit: history, selection, page
shown, the bar. The main window owns the save.

| Phase | Window | Leaves by |
|---|---|---|
| none | click-through | `game_overlay_arrange` from the main window |
| `starting` | hidden; whole monitor; page told `arrange` | the page's first beat: pointer, then keys, then shown: `on`. None within 30 s: `page-quiet` |
| `on` | takes pointer and keys | any end below; `game_overlay_arrange_save`: `saving` |
| `saving` | the same; the idle clock stands | the main window's answer: yes ends with `saved`, no goes back to `on`. None in 15 s: back to `on`, the page told `no-answer` |

Every end (`ArrangeEnd`), and whether the unsaved arrangement is kept in the host's memory:

| `why` | When | Kept |
|---|---|---|
| `saved` | the main window saved it | no |
| `cancel` | **Cancel** on the bar | no |
| `editor` | **Open in editor** on the bar, nothing to save or not saved on purpose ([Build on screen](#build-on-screen)) | no |
| `esc` | Esc in the window | yes |
| `stopped` | **Stop arranging** in the app (`game_overlay_arrange_stop`) | yes |
| `flag` | `--overlay hide` or `toggle` | yes |
| `switch-off` | `enabled` went from on to off | yes |
| `settings` | `design` or the monitor was chosen anew | yes |
| `monitor-gone` | the monitor list changed, or `Msg::Monitors` | yes |
| `design-gone` | the place is empty or cannot be read | no |
| `idle` | 120 s without input; counted down on the bar from 30 s | yes |
| `page-quiet` | no beat for 4 s; then as a page that ended (`retry`) | yes |
| `page-ended`, `window-gone` | as in Window life | yes |
| `error` | the window could not be placed, shown or given the pointer | yes |

App exit and the main window closed for real close the window as today. A fault in the host's
thread closes it too (`run_guarded`) and turns the extra commands off. A **Preview** asked for while
arranging is refused (`invalid`).

**Ended while `saving`** (Esc, the switch, a lost monitor): the main window may have written the
design already. The host remembers that session (`Late`), and its late "yes" drops the kept
arrangement, chooses the saved place and sets `scale` to 1; no Preview starts. After `settings` the
player's new choice of overlay stays. In the main window the toast waits for the save under way and
offers nothing when it went through (`ArrangeTrack`).

Esc with every change undone is sent as `cancel`: nothing is left to continue. Esc hands over what
was moved in the last second first, and each drag is told as it ends.

One kept arrangement at most, memory only: the last one, with its place and the monitor's size.
Dropped by a start without `resume`, a start for another place, another monitor size, the design
deleted, exit. While it is there the buttons read **Arrange on screen (continue)**.

### Pointer and keys, per route

Small calls on `Desk` (`commands`, `pointer`, `keys`), done by `Surface`; the host keeps their order.
**On**, after the page's first beat, pointer and keys while the window is still hidden: its first
picture is then the first moment it takes anything, and no later frame of the compositor is waited for.

| | Layer shell | KWin rule | Plain, X11 | Plain, Windows |
|---|---|---|---|---|
| 1. Whole monitor | margins 0, size | rule: place, size, `acceptfocus=true`; one write, one reconfigure | move, resize | `set_position`, `set_size` |
| 2. Pointer | input region whole | the same | the same | `WS_EX_TRANSPARENT` off |
| 3. Keys | `gtk_layer_set_keyboard_mode` on-demand (2) when `gtk_layer_get_protocol_version` is 4 or more, else none | GTK `accept_focus` | GTK `accept_focus` | `WS_EX_NOACTIVATE` off |
| 4. Show | as today | as today | as today | `SetWindowPos`, no activate |

On Windows the two styles are set directly: tao takes the window for hidden and hides it at each
change of a flag of its own.

No call asks for the focus. KWin 6.8 gives it to the layer surface as it shows (so Esc works at
once), and with the KWin rule at the player's first click.
`arrange.keys` tells the page whether keys can come at all; without them the bar's hint leaves Esc
out. Keys used: Esc, and what `OverlayCanvas` and the editor take already (arrows, Delete, Ctrl+Z,
Ctrl+Y). No text field in the window.

**Off** (`Engine::end_arrange(why)`, the only way out), in this order:

1. Pointer off: the flag the `map` handler reads, then the empty region now (`queue_draw` so it is
   committed); Windows `WS_EX_TRANSPARENT`. If that fails the window is destroyed.
2. `display::arranging(false)`: the three commands are refused again.
3. Keys off: keyboard mode none; `accept_focus(false)`; `WS_EX_NOACTIVATE`. Windows, if ours is in
   front: `SetForegroundWindow` on the window `front.rs` saw before. Not tried.
4. Hide. The desktop gives the focus back to the window before, the game. Should 3 or 4 fail, the
   window is destroyed too.
5. `arrange-end` to the page, `ended` to the main window.
6. The KWin rule back to `acceptfocus=false` at once (`Desk::shut_rule`), whether or not anything
   shows after it, also on quit; a failure is only logged. An app that is killed while arranging
   leaves the line until the overlay is next placed. Then a round as ever: place, `hello`, show. KWin reads a changed rule 200 ms after it was
   asked, and a window shown before that got the focus and kept it, so this place waits 600 ms.

**A monitor that goes while it is arranged on** (`monitor-gone`, `window-gone`), layer shell: KWin
then leaves no window active, and keys would reach nothing until a click. So before the overlay
shows again, click-through and on a monitor that is there, its window takes the keyboard once and is
hidden again (`Desk::focus_back`, a second at most): KWin then gives the focus to the game. If
nothing is to be shown, nothing is done. The other routes need none of it.

A guard beside the host: while the pointer is on, `Surface` runs a thread
(`starorg-game-overlay-guard`) that the host renews each round; 5 s without, it does steps 1 to 4 on
the event loop by itself. So a host that hangs does not leave a window that eats clicks. The host
that goes on finds that out and ends with `error`.

While arranging the game is not the focused window once the player clicked: a panel of the desktop
may show over it, and on Windows exclusive full screen may minimise. Borderless, as the guide says.

### Contract

**TypeScript, pasted as it is by both builders** into `app/src/lib/contract/gameOverlay.ts` (two
equal edits join without a conflict); Rust mirrors it in `contract/game_overlay.rs`.

```ts
export type GameOverlayState = 'off' | 'waiting' | 'shown' | 'preview' | 'arrange';
export type ArrangeEnd = 'saved' | 'cancel' | 'esc' | 'editor' | 'stopped' | 'flag' | 'switch-off' | 'settings' | 'monitor-gone' | 'design-gone' | 'idle' | 'page-quiet' | 'page-ended' | 'window-gone' | 'error';
/** In `GameOverlayStatus`: `arrange: GameOverlayArrange | null; arrange_draft: string | null` (the place whose arrangement is kept). */
export interface GameOverlayArrange { session: number; slot: string; phase: 'starting' | 'on' | 'saving'; idle_left_s: number | null }
/** What the window draws and adds from. Built and read in TypeScript only; Rust passes it on. */
export interface ArrangeKit { v: 1; design: unknown; panels: Record<string, unknown>; looks: Record<string, unknown>; catalogue: { ref: string | null; name: string; from: string; cells: [number, number] }[]; in_obs: 'on' | 'off' | null }
export type ArrangeOutcome = { ok: true; slot: string } | { ok: false; why: 'conflict' | 'full' | 'error'; message: string };
/** `arrange` to the window. Logical px of the monitor, counted from its corner. */
export interface ArrangeStart { session: number; slot: string; monitor: { name: string | null; w: number; h: number }; k: number; page: string; rects: Record<string, Record<string, [number, number, number, number]>>; keys: boolean; idle_s: number; kit: ArrangeKit; draft: unknown | null }
export const GAME_OVERLAY_ARRANGE_EVENT = 'game-overlay-arrange';
export type GameOverlayArrangeMessage =
  | { kind: 'save'; data: { session: number; slot: string; design: unknown; copy: boolean; force: boolean; open: boolean } }
  | { kind: 'ended'; data: { slot: string; why: ArrangeEnd; draft: boolean } };
// GameOverlayCommandMap, in this order after game_overlay_ready (GAME_OVERLAY_COMMAND_NAMES too):
//  game_overlay_arrange:       [{ req: { slot: string; kit: ArrangeKit; resume: boolean } }, GameOverlayStatus];
//  game_overlay_arrange_stop:  [Record<string, never>, GameOverlayStatus];
//  game_overlay_arrange_saved: [{ req: { session: number; outcome: ArrangeOutcome } }, GameOverlayStatus];
//  game_overlay_arrange_beat:  [{ req: { session: number; active: boolean; draft: unknown | null } }, null];
//  game_overlay_arrange_save:  [{ req: { session: number; design: unknown; copy: boolean; force: boolean; open: boolean } }, null];
//  game_overlay_arrange_end:   [{ req: { session: number; why: 'cancel' | 'esc' | 'editor' } }, null];
```

`session` is a `u32` the host counts up at each start. `GameOverlayStatus.state` is `arrange` in
all three phases.

**Main window only** (the command checks `window.label() == "main"` itself; refused elsewhere):

| Command | Does | Refuses |
|---|---|---|
| `game_overlay_arrange` | Starts for `slot` on the chosen monitor. The window is opened if it is not there. `resume`: start from the kept arrangement of that place, if any. Changes no setting | `invalid`: arranging already; the kit over 2 MiB; this desktop cannot (the status text). `not-found`: no overlay there, no monitor |
| `game_overlay_arrange_stop` | Ends with `stopped` | never; nothing to stop is fine |
| `game_overlay_arrange_saved` | The answer to `save`, also when it ended meanwhile | `invalid`: another `session`, or not `saving` |

**The overlay window only, and only while arranging.** `game-overlay-commands.json` gets a second
list, `"arranging"`, with these three; `display_may_call` counts it only while
`display::arranging(true)` holds (an `AtomicBool` the host sets), and each command checks the label,
the phase and `session` again. Anything else: `invalid`, nothing happens.

| Command | Does |
|---|---|
| `game_overlay_arrange_beat` | Every second from the page. `active`: a pointer or key event since the last one. `draft`: the arrangement, only when it changed; kept by the host (256 KiB at most, else not kept) |
| `game_overlay_arrange_save` | `on` only. 256 KiB at most. Sends `save` to the main window; the host does not read the design |
| `game_overlay_arrange_end` | `cancel` or `esc` |

**Events.** To the window, as `game-overlay-page` kinds:

| `kind` | `data` |
|---|---|
| `arrange` | `ArrangeStart`. Sent hidden; the normal messages stop until `arrange-end` |
| `arrange-idle` | `{ left_s }` each second from 30 down; `null` when input came again |
| `arrange-saved` | `{ ok: false, why, message }`, `why` as `ArrangeOutcome` or `no-answer` |
| `arrange-end` | `{ why }`: drop the layer; `hello` follows |

To the main window only (`emit_to("main", ..)`): `game-overlay-arrange`, `GameOverlayArrangeMessage`.

`rects` come from `fit.rs` (a new `on_monitor`, the same sum over the whole monitor, for every
page). `beat` to the page goes on. The capability stays as it is: listen and unlisten.

### The canvas takes the monitor's shape

Pure, in `app/src/lib/designer/overlayArrange.ts` (`screenCanvas`, `toScreen`); the cases are in the
fixture's `screen`, and a Rust test lays each `canvas` out on its `monitor` at scale 1 and finds
`rect` again within half a pixel.

The window works on a copy made at the start: its canvas has the monitor's shape, and each part is
where and as large as it showed: `x = rect.x / mw`, the others the same way. That copy is what is
drawn while arranging, what **Save** writes, and what shows after, with `scale` put to 1: so nothing
the player placed moves or stretches at Save. `fit` and `anchor` no longer matter on this monitor.

The canvas's shorter side `c` is chosen so type keeps its size on screen, `T = overlayScale(design) * k`.
With `m` the monitor's shorter side and `n = m / 1080`:

```text
c = m / T                    when T > n          (1 % apart counts as equal)
    g * m / T                when T < n
    clamp(m / k, 1080, 1080 g) when equal; g: the most overlayScale grows a look's type
canvas = mw * c / m  x  mh * c / m, whole px; both sides by one factor into CANVAS_W and CANVAS_H
```

A 1920 x 1080 design on a 4096 x 1728 monitor gets 2560 x 1080. Where the limit cuts it, type
comes out larger than before and the bar says so once. The limits are read from the two constants,
never written as numbers (the larger canvas raises them), and so is `g`, 4 since the
canvas goes to 7680. The fixture's cases are for 2.2 and 3840: a test hands the limits in, so
raising them does not change the fixture. A kept arrangement is used only when its canvas is this one.

### Save

The page sends the working design. The main window (`app/src/lib/designer/arrangeSave.ts`, mounted
with the app, not with the Designer):

1. Reads it with `parseOverlay`; no design, or any issue: `error`. Another `session` than the one
   it started: `error`.
2. `copy`: `freeOverlaySlot`, none: `full`; the name by `copyName`. Else the place itself.
3. `designer.change` with `withOwnItems` and `putOverlayDesign`, as `OverlayEditor.save`. "Unchanged"
   means the place still holds the design the kit was built from; else `conflict`, and the bar
   offers **Save over it** (`force`), **Save as a copy**, **Keep arranging**.
4. Answers `game_overlay_arrange_saved`.

On yes the host ends with `saved` (click-through first), then sets `design` to the saved place and
`scale` to 1, reads the designs again at once, and starts a Preview when the game is not running, so
the result is seen. A copy becomes the overlay shown in game; the original, in OBS too, is as it was.

`kit.in_obs` is the Stream overlay switch as the main window saw it, `null` in a build without it:
every saved design is served while it is on. Off, a design can still be a source in OBS, so **Save**
asks when the canvas changes its shape or size: "If this overlay is a source in OBS, its shape changes
there too." with **Save anyway**. With it on, **Save** first says "This overlay is also on your stream. Its shape changes there
too." with **Save for both**, **Save as a copy**, **Keep arranging** (a second Cancel beside the
bar's own would read as the one that ends it).

### The page and what it shares

`GameOverlayApp.svelte` loads `ArrangeLayer.svelte` by a dynamic import on `arrange`, so the page's
size budget and "no screen of the app" hold as tested. No second copy:

| Shared | Change |
|---|---|
| `OverlayCanvas.svelte` (drag, corners, snapping to edges, centre, margin and parts, keys) | new props `panels`, `looks` (handed to `OverlayFace`, default the store) and `bare` (no checkerboard, border or rounding). With `maxHeight` the monitor's height it fills the window |
| `lib/designer/history.ts`, `overlayDesigns.ts` (`addPart`, `patchPart`, `removePart`, `snapMove`, `snapResize`, limits) | none |
| The editor's `add`, `place`, `takeOff` and its panel list | moved as pure functions into `lib/designer/overlayEdit.ts`; `OverlayEditor.svelte` calls them. Touch only those script lines there: the fixes beside this change that file too |
| `overlaySample`, `SAMPLE_TEAM` | none; parts hidden by a rule draw as in the editor (`hidden="faint"`) |

The bar (`ArrangeBar.svelte`): Save, Save as a copy, Cancel, Undo, Redo, Add panel (from
`kit.catalogue`), Remove, the page picker when there are two pages or more, the idle countdown, one
line of words (`aria-live`). Dragged by its grip, kept on screen, it starts top centre. Esc ends it at
once, also with a part chosen or the list open. Every drag is an undo step of its own.

The main window: `stores/gameOverlay.svelte.ts` gets `arrange(slot)` (loads the designer, builds
the kit with `arrangeKit`, sets `resume` when `arrange_draft` is that place) and `stopArranging()`;
the three buttons; while arranging they read **Stop arranging**. In the editor a changed design is
saved first, as **Add to OBS** does; an open editor with nothing unsaved takes over what was arranged. `ended` becomes a toast, with **Continue** when `draft`.
Status line: "Arranging (name) on (monitor). Save or Cancel on the bar."

### Who writes which file

| Host | Page |
|---|---|
| `game_overlay/arrange.rs` (new), `host.rs`, `host_tests.rs`, `desk.rs`, `mod.rs`, `fit.rs`, `layer_shell.rs`, `kwin_rule.rs` | `GameOverlayApp.svelte`, `components/designer/ArrangeLayer.svelte`, `ArrangeBar.svelte` (new) |
| `contract/game_overlay.rs`, `contract/mod.rs`, `mock_game_overlay.rs`, `tests_game_overlay.rs` (scenes `arrange`, `arrange-saving`, `arrange-draft`) | `lib/designer/overlayArrange.ts`, `overlayEdit.ts`, `arrangeSave.ts` (new), `gameOverlayPage.ts` |
| `display.rs`, `game-overlay-commands.json` | `OverlayCanvas.svelte`, `OverlayEditor.svelte`, `OverlaysTab.svelte`, the Game overlay page, `stores/gameOverlay.svelte.ts`, `gameOverlayCard.ts` |
| `lib/contract/samples.gen.json`, regenerated | `lib/contract/mock-game-overlay.ts` (`&gameoverlay=arrange`, and `game-overlay.html?arrange` plays the fixture) |
| `scripts/game-overlay-proof.py`, the two examples | `app/tests/gameoverlayarrange.test.ts` (new), the guides |
| `lib/contract/gameOverlay.ts`: the block above, nothing else | the same block, then `gameOverlayApi` |

The page's branch adds `arrange: null, arrange_draft: null` to the statuses in `samples.gen.json`
by hand so its check passes; at the join the host's regenerated file wins. The host takes the
fixture from this spec's commit and does not edit it.

### What it needs of the three fixes built beside it

On `feat/game-overlay`, by another builder, not designed here:

- **The main monitor on Wayland**: `Screen.primary` is the desktop's own; arranging uses `screen()`
  as showing does.
- **Show in game in the editor**: nothing. The editor's button sits beside it.
- **The larger canvas**: `CANVAS_W` and `CANVAS_H` equal in Rust and TypeScript, and a design at the
  limit read by both.

### Tests

| What | Where |
|---|---|
| Every phase and every end; click-through before the page and the main window are told; the kept arrangement and when it is dropped; idle, quiet and save clocks | `game_overlay/arrange.rs`, `host_tests.rs` (the fake `Desk` records the order of calls) |
| The flag, a setting, a display, the overlay window outside the mode and a wrong `session` start or change nothing | `host_tests.rs`, `display.rs`, `deeplink_tests.rs` |
| The three commands are refused for the window while not arranging, and for every other label always | beside `the_game_overlay_may_call_its_two_commands_and_no_other` |
| The fixture reads into the Rust types and back unchanged; `screen` laid out again | `tests_game_overlay.rs`, `fit.rs` |
| `screenCanvas`, `toScreen`, the fixture's messages, a kit read back | `app/tests/gameoverlayarrange.test.ts` |
| `arrangeSave`: ok, copy, full, conflict then force, a design that is not one | the same, with a fake store |
| `overlayEdit`: the editor's cases, unchanged | `app/tests/overlaydesigns.test.ts` |
| The page's static size, and that `ArrangeLayer` is not in it | `gameoverlaypage.test.ts` |
| The app's own button, bar and save with the real host; the saved overlay shows where it was placed; the copy leaves the original | `scripts/game-overlay-proof.py arrange-page`, the same |
| A click reaches a window under the overlay before and after, not while; Esc ends; a killed page and a stopped host leave it click-through; focus is back | `scripts/game-overlay-proof.py arrange`, off-screen KWin only, through `nogpu.sh` |

By hand, by the owner: over the real game on KDE (does the game keep its picture while it is not
focused; is the focus back after Save). Never tried: Windows, X11.

### Out of this step

Rules, looks, effects, page logic, names and panel contents (the editor); typing; touch gestures
beyond one pointer; a part across two monitors; a layout per monitor; anything on the LAN, in OBS pages or over MCP. Parts of this list moved into
[Build on screen](#build-on-screen) and [global keys](hotkeys.md): adding parts, effects, simple show rules and a part's party
options.

## Build on screen

**Status: built 2026-12-26** on `feat/overlay-build-on-screen` (from `local/2.2`). Owner ask
(2026-12-26): "the overlays should not just have an arrange in that shows on your main monitor but a
full overlay builder like the arrange". Arrange on screen becomes **Build on screen**: the same mode,
the same window, host, keys, clocks, save and privacy as [Arrange on screen](#arrange-on-screen),
and on top of moving and sizing the player builds the overlay there: adds, removes, duplicates and
orders parts, and sets what a part does, over the real game.

### What changes for the player

| | |
|---|---|
| Name | Every button and text says **Build on screen**, **Build on screen (continue)**, **Stop building**; status "Building (name) on (monitor)". Code, commands, events, the `arrange` state, the fixture and this spec's `#arrange-on-screen` anchor keep the old name: nothing stored or scripted changes |
| Parts drawer | **Parts** on the bar opens a drawer: the editor's list (`partList.ts`: the same groups, the same folded groups in `starorg:overlay-parts-folded`, the same search), the parts that cannot work now left out as in the editor (party parts outside a relay room, Navigation parts with Navigation off; one foot line each; overlay-designer.md, "Parts that need something"), followed live by the window from the `plugins` and `relay` events. A click adds the part; a drag (6 px) carries it and a drop on the screen puts its middle there. A new part gets its default size (`partSize`) and the first free place from the upper left inside the safe margin that lies over no part **and not over the middle 30 % x 40 % of the screen, the bar or the drawer** (`addPart(.., keepCentre, avoid)`); with no such place, the first free of parts and chrome, then of parts; then the middle. It is selected at once |
| Inspector | A selected part opens a small plate: **Size** (- and +, 5 % a step), **Comes and goes with** (No effect, Fade, Slide), **Shows** (Always, or one of the page logic's contexts: In a ship, On foot, Ground vehicle, Quantum travel, Mining, Salvage; a rule made in the editor reads "Your own rule (from the editor)" with its words and stays until another choice), for a panel with a party list **Party list** (Own settings for this part; Leave me out, Group by squad, My squad first, My squad only, worded as in the panel editor), **Duplicate**, **Bring forward**, **Send back**, **Remove** |
| Keys | Delete or Backspace removes the selected part, Ctrl+D duplicates it, Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y undo and redo, arrows as before. **Esc**, in this order: clears the drawer's search, closes the inspector (unselects), closes the drawer, then ends as before (keeps what was changed). No text field but the search: the inspector is checkboxes, radios, one select |
| History | One history of 50 steps for everything in the mode: moves, sizes, adds, removes, duplicates, order, inspector changes. Undo and Redo on the bar |
| Open in editor | On the bar. Nothing changed: ends (`editor`), and the app opens the overlay editor on it and comes to the front. Changed: asks **Save and open** (a save with `open`; the OBS question as for Save), **Open without saving**, **Keep building** |
| New overlay on screen | On the Game overlay page. Makes an empty overlay ("My overlay", the next free place) with the canvas of the chosen monitor, and starts the mode on it with the drawer open (the page opens the drawer by itself when the page shown has no parts). Ended without a save and without anything kept, the empty overlay is deleted again. Not when the eight places are taken |
| Chrome | The bar, the drawer and the inspector each have a grip (pointer or arrow keys), stay on the screen, and keep their place while the app runs (module memory of the window's page). The drawer folds to its title row; at most 340 px wide and 70 % of the screen high, the inspector 320 px and 70 %; both scroll. The inspector starts on the side away from the selected part. The live overlay stays hidden under the copy, the game keeps running |

### What stays in the editor, and why

| What | Why |
|---|---|
| Pages: add, duplicate, rename, order, remove; page logic | A new page shows only by page logic: that needs the rule table, a wide form |
| The overlay's look, a page's look, follow the maker, CrimeStat, sound, canvas size | Overlay-wide: they change every part at once; the canvas is the monitor's here by design |
| Rules beyond the six contexts | `RuleBuilder` is a tree of selects and number fields made for the main window's styles; a rule made there is kept and named |
| Exact X, Y, W, H in pixels | Typing fields; drag, arrows and Size do it here |
| A panel's own contents (elements, labels, the party list's size and rows) | The panel editor's; the party list's four switches are the part's own (below) |
| Share, Add to OBS, Copy for another size, the picture behind | Main window things |

### A part's own party options

`OverlayPart.party?: { hide_me, squads, my_squad_first, my_squad_only }`, four booleans, all four
written when present; absent: as the panel says. Read by allowlist in `overlayDesigns.ts` and
`designer/overlay_design.rs` (`fixtures/overlay-design.json` case "a part's own party options"),
served with the part only when present, and drawn by putting them on every party element of that
part's panel, stacks included (`partOptions.ts` `withParty`), in the editor, over the game and on the
design page. It changes how the room is listed, not who may see it: team parts stay out of every OBS
design page and LAN screen as before.

### Contract changes

No new command. Narrow changes, `fixtures/game-overlay-arrange.json` with them (`samples.gen.json` and `game-overlay-page.json` are unchanged: no message to the page changed):

- `game_overlay_arrange_save` and the `save` message to the main window: `open: boolean` (default
  false). The host keeps it with the save under way.
- `game_overlay_arrange_end` `why`: `editor` besides `cancel` and `esc`; `ArrangeEnd` gets `editor`,
  not kept.
- The host brings the main window to the front (`Desk::focus_main`: unminimize, show, focus) after
  an end with `editor` and after a save asked with `open`, once the window is click-through and hidden.
  The main window opens the overlay editor on that place (`designer.editNext`).

### Tests

| What | Where |
|---|---|
| A new part's place: free of parts, the middle and the chrome, inside the canvas, default size; a full page; a drop at a point; a new overlay's canvas | `app/tests/buildonscreen.test.ts` |
| Duplicate, order, remove and the inspector's edits as one undo step each; the plates' places | `app/tests/buildonscreen.test.ts` |
| Show presets found again; party options read, written, served and drawn; TS and Rust read the shared case alike | `app/tests/buildonscreen.test.ts`, `overlaydesigns.test.ts` (fixture), `designer::overlay_design_tests` (fixture, `a_parts_own_party_options_reach_the_page`) |
| `open` and `editor` through the contract; the end not kept; the main window brought forward | `contract/tests_game_overlay.rs`, `game_overlay/arrange.rs`, `game_overlay/host_tests.rs` (`open_in_editor_brings_the_app_forward_after_the_window_let_go`), `gameoverlayarrange.test.ts` (mock host, label and input rules) |
| Drawer, adding, inspector on a party list, 1280 x 720, 5120 x 2160, a light look, Esc order, Open in editor | `app/scripts/render-arrange.cjs` |
| New overlay on screen and Open in editor with the real host | `scripts/game-overlay-proof.py arrange-page`, off-screen KWin only |

## Privacy: where anything goes

| Sink | What | Rule |
|---|---|---|
| The overlay window | The design, the values its shown parts read, alert cards, teammates | This PC, IPC only. No port, no file |
| The overlay window while arranging | The design as saved, your panels and looks, the panel list. Made-up values and teammates only | The same. It hands back a design; the main window saves it |
| `config.toml` | The settings above | No value from the game |
| Activity and logs | State changes, errors | Never a value, a teammate, or a message's content |
| `kwinrulesrc` | Title, layer, place, size | Added and removed only by the player's button; place and size kept up to date while it is there |
| Relay, bridge, LAN, OBS pages | Nothing | Unchanged; their tests keep passing |

Identity signals never reach the page, but `nav.*` where the player is: Navigation's parts are drawn here
and read it only with Navigation's own **Show my position over the game** on
([nav spec](nav-game-overlay.md#over-the-game-22)); no OBS page or other sink gets it.

## From GameHail (the owner's own, MIT)

| There | Here |
|---|---|
| `scripts/install-kwin-rule.sh`: layer forced, no focus, `Order`, reconfigure | `kwin_rule.rs` (noted in its header) |
| `ui/kwinplace.py`: KWin 6.8 keeps places in memory | we write the place into our rule ourselves |
| `docs/ui.md`: one fixed size; testing in `kwin_wayland --virtual` | the rule route's size; `scripts/game-overlay-proof.py` |
| `overlay.py`: repaint only on an event | the page's drawing rule above |
| `hotkeys.rs` | later, see `--overlay` |

Its window takes clicks for dragging, so its flags alone are not click-through: ours adds the
empty input region, set again on every map (whole only while arranging).

## Packaging

- AppImage: `tauri.appimage.conf.json` (`bundle.linux.appimage.files`) adds the release runner's
  `libgtk-layer-shell.so.0` (Ubuntu 22.04: 0.7.0) with its licence texts (LGPL 3 or later, mostly
  MIT; also in the notices). Only release.yml passes that file, so a local build needs no library.
- deb `recommends`: `libgtk-layer-shell0`. rpm: `gtk-layer-shell` (Fedora) and
  `libgtk-layer-shell0` (openSUSE). Never a hard dependency.
- Windows "in front" needs `windows` 0.62 with `Win32_UI_WindowsAndMessaging` for every build, not
  only the Store one. Already in the lock file.

## Work split

**A. Backend** (Rust): `[game_overlay]` in `starorg-core`; `fit.rs`, `plan`, `retry`; `Host` and
its thread; `PageState::step` shared with the server; the `serve` change; commands, the guard and
both lists; `--overlay`; `background_wanted`; exit and close; the mock backend's answers; contract
samples.

**B. Page and settings** (Svelte): `DesignOverlayView.svelte` out of `DesignOverlayApp.svelte`;
`GameOverlayApp.svelte` and its entry; the Tauri transport for `designPage`; the Game overlay page,
the button on each overlay, quick settings, nav and search; guides and the privacy page.

Between them: this section's tables, `GameOverlayStatus`, the fixture, and
`app/src/lib/contract/mock-game-overlay.ts`, so B is built against the mock while A is not merged.

## Tests

| What | Where |
|---|---|
| `plan`: every row of Window life and every reason | `game_overlay` unit tests |
| `fit`: the owner's monitor, upright canvas, a part as wide as the canvas, no new overlap, box and cut | the same |
| The main monitor: the owner's four, the primary not the first; no order; a compositor that is silent or talks nonsense | `main_monitor` unit tests |
| `retry`: 2 s, 10 s, stop, and counting again after 10 minutes; `settle`: longer each time | the same |
| Settings: defaults, bad values, round trip | `starorg-core` config tests |
| Team parts in the window's config; `teammates_are_in_no_design` and the LAN test unchanged | `designer::overlay_design` |
| Sound never in a message; CrimeStat by the window's switch | `game_overlay` feed tests |
| The window may call its two commands and no other (three more only while arranging); the main window keeps all | beside `the_display_may_call_only_its_listed_commands` |
| `--overlay`: the three words, anything else, with a link | `deeplink_tests.rs` |
| Fixture read by the page; nothing drawn after `gone` | `app/tests/gameoverlaypage.test.ts` |
| The page's size budget, and that it has no sound code | `app/tests` |
| Hide then show, monitor change, page killed three times | `scripts/game-overlay-proof.py`, off-screen only |

By hand, by the owner: the real game on KDE with the NVIDIA driver (frame rate with and without),
Windows 10 and 11, X11, a second monitor unplugged while shown.

**Rules of the game: unknown**, as the [navigation spec](nav-game-overlay.md#the-window-over-the-game)
says. Read that thread before release.
