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
picture is read.**

Tracking issue: [#179](https://github.com/voidput/starorg-codex/issues/179). Branch
`feat/game-overlay`. Release 2.2.

**Built:** the window and its backend (part A of the [work split](#work-split)), and the page, its settings,
**Show in game** and the guides (part B). `scripts/game-overlay-proof.py` runs it in an off-screen
KWin 6.8; its `pictures` runs the app's own built pages. The packages' share is written; the AppImage
is not built yet. The proof hides the graphics card: KWin then gives each window one frame, so the
proof asks for the next ones itself, and a moving picture on a real desktop is not proven. It fails
when a part is not in its picture. Not run yet: the proof since the changes of 2026-12-26 below
(a window the desktop closes, a monitor that blinks), and with gtk-layer-shell 0.7. Never
tried: Windows, X11, GNOME, a real GPU, a real game.

## Decisions

1. **Its own transport**: Tauri commands and events. It works with the Stream overlay switch off,
   opens no port, and its page is not counted as an OBS page.
2. **No second copy.** Rules, page logic and the allowlist stay in `designer/overlay_design.rs`; the
   drawing moves out of `DesignOverlayApp.svelte` into one component both pages use.
3. **Team parts show here** (party, fleet, target, help): it is the player's own screen. They stay
   out of every OBS design page and LAN screen. Need help shows calls and has no key.
4. **View only.** Buttons are lamps. The window can call two commands, neither sends anything.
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
| Game in front | Windows only: the foreground window's process id; the overlay's own window counts as the program before it | every 250 ms while the game runs |
| Monitors, and which is the main one | `main_monitor::now` ([below](#the-main-monitor)) | every 3 s while the switch is on |
| The design, the view, values | the feed (below) | at most every 250 ms |
| Hidden by the player | the flag or the page's button; not saved | on change |

### Window life

| Event | What happens |
|---|---|
| Switch on, game not running | No window. The stream is asked for (below) |
| Game starts | Window built hidden, page loads, shown once the page said `ready` and a part shows |
| Nothing to show (no part by rule, no live alert card) | Hidden 400 ms later, so a fade can end. No surface while hidden |
| Game not in front (Windows) | Hidden at once; shown again when it is |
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

Not `relay_need_help`, not `telemetry_trigger`, not `get_settings`.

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
primary, and each output's place and mode. The first that answers counts:

1. the window system's own primary (X11, Windows);
2. the first output of KDE's order that is there;
3. the largest landscape monitor; without one, the largest.

The display windows use the same answer (their list, and the size of a first open). A monitor's
size is shown to the player in its real pixels (`pixel_width`, `pixel_height`); GTK's rectangle
stays what places are matched by. Not asked: XWayland's primary (it can start XWayland) and
kscreen over D-Bus (KDE only as well, and heavier).

## Where the player finds it

1. **Sidebar, Cockpit group: "Game overlay"**, right under Stream overlay, while it is on or its
   page is open: the sidebar lists nothing that is off. Off, it is found by the ways below and by a link on
   the Stream overlay page. Experimental badge.
2. **Designer > Overlays**: **Show in game** on each of the player's overlays and in the overlay editor, which saves
   first (chooses it, turns the
   switch on, starts a Preview).
3. Live telemetry's quick settings: the switch. Settings search and Ctrl+K: "overlay in game",
   "open overlay", "HUD over the game".

The page, top to bottom: the switch **Show over the game** with the status line; **Preview** and
**Hide now** / **Show again**; the design (the player's overlays as cards, or "Use a ready-made
one"); monitor; size; opacity; Keep together / Use the whole screen and the corner; CrimeStat;
"Only while the game is in front" (Windows; elsewhere a line that it shows while the game runs);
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
| `game-not-in-front` | The game is not in front. |
| `opening` | Opening. |
| `hidden` | Hidden by you. Show again, or run the command. |
| `nothing-to-show` | On. No part of this overlay shows right now. |
| `page-failed` | The overlay's page stopped three times. The app is fine. Try again. |
| `error` | Could not open the window: (the text) |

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

A key of its own, later and opt-in: GameHail's `rust/crates/gamehaild/src/hotkeys.rs` reads keys
from `/dev/input` without grabbing them (needs the `input` group). Not in this step.

## Privacy: where anything goes

| Sink | What | Rule |
|---|---|---|
| The overlay window | The design, the values its shown parts read, alert cards, teammates | This PC, IPC only. No port, no file |
| `config.toml` | The settings above | No value from the game |
| Activity and logs | State changes, errors | Never a value, a teammate, or a message's content |
| `kwinrulesrc` | Title, layer, place, size | Added and removed only by the player's button; place and size kept up to date while it is there |
| Relay, bridge, LAN, OBS pages | Nothing | Unchanged; their tests keep passing |

Identity signals never reach the page. `nav.*`, when it comes, stays off here too until switched on.

## From GameHail (the owner's own, MIT)

| There | Here |
|---|---|
| `scripts/install-kwin-rule.sh`: layer forced, no focus, `Order`, reconfigure | `kwin_rule.rs` (noted in its header) |
| `ui/kwinplace.py`: KWin 6.8 keeps places in memory | we write the place into our rule ourselves |
| `docs/ui.md`: one fixed size; testing in `kwin_wayland --virtual` | the rule route's size; `scripts/game-overlay-proof.py` |
| `overlay.py`: repaint only on an event | the page's drawing rule above |
| `hotkeys.rs` | later, see `--overlay` |

Its window takes clicks for dragging, so its flags alone are not click-through: ours adds the
empty input region, set again on every map.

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
| The window may call its two commands and no other; the main window keeps all | beside `the_display_may_call_only_its_listed_commands` |
| `--overlay`: the three words, anything else, with a link | `deeplink_tests.rs` |
| Fixture read by the page; nothing drawn after `gone` | `app/tests/gameoverlaypage.test.ts` |
| The page's size budget, and that it has no sound code | `app/tests` |
| Hide then show, monitor change, page killed three times | `scripts/game-overlay-proof.py`, off-screen only |

By hand, by the owner: the real game on KDE with the NVIDIA driver (frame rate with and without),
Windows 10 and 11, X11, a second monitor unplugged while shown.

**Rules of the game: unknown**, as the [navigation spec](nav-game-overlay.md#the-window-over-the-game)
says. Read that thread before release.
