---
title: "Navigation and in-game overlays, with StarOrg Lab and Snares links"
tags: [docs, plans, specs]
status: active
updated: 2026-12-27
---

# Navigation and in-game overlays, with StarOrg Lab and Snares links

Owner ask (2026-12-25): overlays for travelling like an existing map tool's video, and other overlays,
as a plugin, tied to the Lab's map by deep links, and for Snares too. **Built:** the
`crates/starorg-nav` crate (maths, places, daylight), the plugin with its Navigation page, and the
`nav/go` link; and live guidance (#178): the clipboard pickup, the turn, distance, time, speed and height
with the estimate, "I am here", the `nav.*` signals, the heading strip and the planet radar in the Designer
with a ready-made screen; and, for 2.2, the same parts **over the game** ([Over the game](#over-the-game-22)):
the heading strip, a words-only **Way to a place** and the planet radar in the game overlay, behind a switch
of their own; and the daylight widget **Light at a place** ([Daylight](#daylight)). Not built: the Snares
link, the daylight list. The window over the game has
[its own spec](game-overlay.md). **Not checked in the game:** the accuracy (step 0b), which way the turn
goes, and the Navigation parts over the real game.

Builds on the [plugin framework](v2-plugin-framework.md), the [stream overlay](obs-overlay.md),
the overlay designer (#160) and Open in Lab (#163). The Lab's side builds on its `live-position`
spec, whose first phases (shared position, paste) are on its main branch.

**Nyx I first** (owner, 2026-12-25). The page opens on Nyx I and is made for it: its 8 regions, guild
halls and sites. The other bodies' places stay in the data and the search, with no work of their own
for now. It makes one check urgent: Nyx I's turn offset has never been checked in the game (step 0b).

## What the video shows

1. Pick a place, or click any point on a planet, on the website; press Directions, Send to desktop.
2. In game, type `/showlocation`. The game puts x, y, z on the clipboard; the desktop app reads it.
3. A card over the game shows distance, time to go, and turn left or right by so many degrees.
4. After each quantum jump, type `/showlocation` again. Repeat it near the end, as the error grows.
5. Extras: planetary radar, range rings, sunset time, card position and size, a show/hide key.

That tool draws a separate click-through window (nothing injected into the game). Between fixes it
estimates from the game's telemetry, which has **no position**. Its README forbids building its
location data into other apps, and gives a noncommercial licence for its code (its web page says
MIT). So: **use none of its code or data.** We do not need either.

## What we already have

| Need | Have it | Where |
|---|---|---|
| Places, with positions that turn with the body | Yes; 26 bodies with surface sites, strongholds on Nyx I included | Lab `map.json`, `map-sites.json` |
| `/showlocation` parser, nearest place, zones | Yes (TypeScript) | Lab `src/shared/position/` |
| How far a planet has turned right now | Yes; checked at 4 bodies only | Lab `spin.ts` `clockTurn`, `turnOffsets.json` |
| Heading, altitude, speed, live | Yes | Codex Live telemetry |
| Reading the clipboard with the game in front, KDE Wayland | Proven | Edge tile `savespot.py` (`wl-paste`) |
| Snare spot, line to fly, "am I in position" | Yes | Lab `src/snares/` |
| `starorg-codex://` links, cold start and running | Yes; relay join only | `app/src-tauri/src/deeplink.rs` |
| Cards, looks, rules, editor | Yes | Designer; #160 for a free canvas |
| A window over the game | **No** | new |

## Shape: two built-in plugins

| Plugin | Kind | Does |
|---|---|---|
| `tools.starorg.nav` "Navigation" | provider | Destination, last fix, estimate. Publishes `nav.*` |
| `tools.starorg.game-overlay` "In-game overlay" | sink | Draws an overlay design over the game |

Two, because each is useful alone: navigation also feeds a cockpit, the Edge tiles, a Stream Deck
key or a phone with nothing over the game; the in-game overlay can show any design, not only
navigation. Both are off by default. Navigation needs no telemetry (optional dependency): without
it there is no estimate between fixes, only the fix itself, for 60 seconds (see "As built" below).

The in-game overlay is a **second place to show a #160 design**, not a second editor: a design made
for OBS can be shown over the game, and the other way round.

For now it is one switch in the app, not a plugin (2026-12-26, [game overlay](game-overlay.md),
decision 6); it becomes one when a second reason comes.

### `nav.*` signals

`nav.dest` (name, body), `nav.distance`, `nav.bearing` (0-359), `nav.turn` (-180 to 180, needs
heading), `nav.eta`, `nav.altitude_diff`, `nav.fix_age`, `nav.quality` (`fix`, `estimate`, `poor`,
`none`), `nav.step`, `nav.sun` (later). For a snare: `nav.spot_offset`, `nav.in_position`.

They tell where the player is, so: masked by default, own grant, **never on a stream overlay**, never sent
to the relay.

**As built** (`crates/starorg-signals`, version 6; `app/src-tauri/src/navlive/`): the first nine above without
`nav.sun`, `nav.dest.body`, `nav.heading`, `nav.speed` and `nav.near1` to `nav.near6` (`name`, `distance`,
`bearing`). All are identity class, so they go by exact name only. Three options of the plugin, all off, serve
them, one a place: **Show my position on this PC's cockpit**, **Show my position on paired devices** and
**Show my position over the game** (2.2). A stream has no switch: the parts are dropped from the served panel
and the values are never in its list.

## How the guidance works

1. **Fix.** Clipboard changes to a `/showlocation` line: take x, y, z and the PC's time.
2. **Body frame.** Subtract the body's centre, turn back by `clockTurn`. The destination is fixed in
   that frame, so the planet's turn no longer matters after this step.
3. **Guide.** Great-circle distance and first bearing to the destination, plus height difference.
4. **Estimate.** Until the next fix, move the point by heading and ground speed
   (`sqrt(speed² - vertical speed²)`). Marked with "≈". Sideways flight is not seen, so quality
   falls with distance flown; at `poor` the card asks for a new `/showlocation`.
5. **Lost.** Quantum travel, a respawn or a change of system drops the fix.

As built (`crates/starorg-nav/src/live.rs`):

- The estimate runs only on frames of the running game, never a replay. With none for 60 seconds the
  position counts as poor. On foot nothing moves it.
- **There** (`ARRIVED_M` = 500 m, fixed): within it, in a straight line with the height
  (`Way::straight`; along the ground alone would say "there" while flying high over the place), the step
  is `arrived` ("You are there"); the way stays in the view (the page still shows the distance and height). Up to it the step is `fly`
  with the full way, whatever the stop distance.
- **Stop distance** (`STOP_M` = 2 km by default, the plugin's choice `arrive`: Off, 500 m, 1 km, 2 km,
  5 km; read every turn of the guidance thread, so a change counts at once) is used only to end guidance
  by itself: within it, in a straight line, guidance ends as "End guidance" does and `View::arrived` (the
  page's "Arrived at <place>") holds the name until the next destination. Only on a real position (fix or
  estimate, never poor) and only once the way was seen longer than the distance since the destination was
  picked (`armed`): a place picked from within it keeps full guidance (and "You are there" within 500 m)
  until the player has been outside it once; coming back within it then ends guidance. Off: guidance all
  the way in, "You are there" within 500 m, never ends by itself. Over the game the way parts draw
  nothing once guidance ended (no destination).
- Joining or leaving a server drops the fix as well. A change of system is seen only through a jump, a
  spawn or the next fix: nothing the app reads names the system.
- **I am here** needs a fix that has not moved since, within 4 km of the place. It keeps the correction in
  degrees per body in the plugin's own storage.
- A `/showlocation` line inside an opened link is shown but does not set the position: only the player does.

**The main risk is step 2.** Nyx I (radius 1,000 km, one turn in 2.48 h) moves about 700 m/s at the
equator. The clock's checked error of 0.01 to 0.14 degrees would be 0.2 to 2.4 km there, and Nyx I's
own offset has never been checked. The logged spots on the owner's PC hold none on Nyx I. Remedy
beyond a check: **I am here** at a known place corrects that body, on this PC only (Lab: `turnFrom`).

**The clock can be some km off even where it was checked.** The Lab's published readings of
2026-12-23 fall behind it at Hurston, by 0.06 degrees at first and 0.34 an hour later: 6 km at Everus
Harbor. Either the planet turns a little slower than the game files say (2.4841 against 2.48 hours),
or the log's times are late. So the card must not promise metres before a correction, and **I am
here** belongs on the card, not in a menu.

### Typing `/showlocation`

The player types it, as in the video. The app never presses keys in the game (framework rule: no
automation).

### Clipboard rule

Read only while the game runs and Navigation is on. Text that is not a `/showlocation` line is
dropped at once: not kept, logged or sent. The privacy page and the plugin's consent say so.

**As built:** an option of the plugin, off by default. No new dependency.

| Desktop | Reader | Password managers' "do not read" mark |
|---|---|---|
| Wayland (KDE, wlroots) | `wl-paste --watch` tells of each change | kept |
| X11, GNOME | `xclip` or `xsel`, asked twice a second | not passed on by these tools |
| Windows | the clipboard's change number, ten times a second | kept |

What was on the clipboard before is ignored: its time is not known. On X11 a line can be half a second
old, up to 350 m on Nyx I. With none of the tools installed the page says so.

## Places in the app

The owner's collected places come from the Lab (2026-12-25): `scripts/build_nav_places.py` bakes them
into `crates/starorg-nav/data/places.json` (208 KB): 2,880 places on 28 bodies, 24 kinds from cities
to caves. `Atlas::find` searches by words and gives the nearest of a kind.

- **No ids are kept.** Of about 1,700 site ids on Nyx I, 80 survived one game update. A saved
  destination is body, spot and name; `Atlas::again` finds its place by name within 500 m.
- Left out: 329 "Unoccupied territory" sites, Fuego's 16 (no turn offset) and 12 ship graveyards of
  Nyx I outside the zone that turns with it (no known position).
- The surface sites are from an older build (5.0.205.33738) than the star map's (5.0.205.51942).
  Bake again when the Lab does.

## Links between the Lab, Snares and the app

### Lab to app (new)

A **Send to StarOrg Codex** button on a map place, on any clicked point of a surface, and on a
snare plan. A website cannot reliably talk to a program on the PC, but it can open a link:

```text
starorg-codex://nav/go?v=1&body=Nyx1&loc=<x>,<y>,<z>&n=<name>&ch=live&sel=<lab id>
starorg-codex://nav/snare?v=1&ch=live&sys=Stanton&pos=<x>,<y>,<z>&r=20000
    &from=<id>&to=<id>&cut=<metres before the destination>&n=<name>&plan=<Snares plan, encoded>
```

- `nav/go` is built on both sides (Lab: branch `feat/open-in-codex`, not published): v, body and loc are
  needed, the rest optional. The Lab's Copy button gives the same text, which the page's search box takes.
- `loc` is metres in the body's own frame. The link carries everything, so the app needs no copy of
  the site list, and a point in the middle of nowhere works like a named place.
- **A link is untrusted.** Rust parses it: known keys only, plain ids, finite numbers within the
  body or system, name at most 80 characters shown as text, whole link at most 2 KB. It only ever
  opens a "Go to ...?" card; it never starts navigation, presses anything or changes a setting.
- Same path as relay join: one pending link, the newest wins, cleared when used or dismissed.
- Before any of this ships, the Lab button says "needs StarOrg Codex 2.x", since a browser gives no
  dependable sign that the link did nothing.

### App to Lab (extends #163)

| From | Opens |
|---|---|
| Destination card | `map.html?channel=&sys=&surf=&sel=` on that place |
| "Where am I" | the same map with `#me=x,y,z,<system>` |
| Snare card | `snares.html#<the plan it came from>` |
| Snare card, "What would I catch here" | Snares' Scout, with `#me=` (check it reads both) |
| Ore, shop, mission place in the app | map; plus **Navigate** where the place has a position |

- `starorg_core::lab` refuses `:` in an id today, and surface sites are `s:Nyx1:<id>`: allow exactly
  that shape.
- **The player's position goes only after `#`**, rounded to 100 m (the Lab's own rule), and only on
  a button that says so. After `?` it would reach the web host's log.

A test in each repository reads one shared list of sample links, so neither side can drift.

## Snares

The Snares app is now `lab.starorg.tools/snares.html` in the Lab repository; the old repository is
archived. Work goes there. The maths stays there too: the app shows a finished plan, it does not
solve one.

| Moment | Card |
|---|---|
| Before | Fly from A toward B. Cut the drive N km before B. Wait at S |
| In quantum | Distance left and "cut at N km" |
| After a fix | 14 km off: which way, along and across the line. **In position** inside the tolerance |
| On station | Routes covered, distance to the nearest armistice zone, whether comms watch the spot |

- The in-quantum figure is a guide. A drive covers up to about 260,000 km in a second, telemetry
  arrives several times a second, and the plan's window is tens of km: nobody hits it by countdown.
  The fix afterwards is what counts, and the card then gives the correction.
- Direction in open space has no compass. Give it as "toward <place>" and distances along and across
  the route. Do not show a left or right arrow there.
- A fleet plan sends each pilot their own spot link.

## Overlays worth making

| Overlay | Shows | Needs |
|---|---|---|
| **Heading strip** | Turn, distance, time, height | nav |
| **Planet radar** | Destination, nearby places, range rings, own heading | nav, places |
| **Trip steps** | Jump to X, leave the atmosphere, fix, fly 224 km | nav |
| **Snare station** | The cards above | nav, Lab link |
| **Daylight** | Light or dark here and at the destination, minutes left, the next hours as a bar | maths built; not timed in game |
| Quantum | Fuel, distance left, lowest height to jump | telemetry (have it) |
| Landing | Height, sink rate, gear, wind-down speed | telemetry (have it) |
| Mining | Rock by scan number, refinery READY | data (have it) |
| Mission and timers | Tracked contract, hangar timers | timers (2.2+) |
| Alerts | The app's alerts in words | have it |
| Return point | "Save this spot": ship, body marker, stash | nav |

Bold: first release. "Return point" is cheap and is what the video's player lacked when they lost
their body.

### Daylight

Owner ask (2026-12-25), after a picture of a daylight page. `starorg_nav::daylight` gives, for any
spot: light or dark, local time (12 is noon), the next sunrise and sunset. Two views:

- **Widget** (cockpit, phone, Edge, overlay): "Light, 36 min left" for where the last fix puts you,
  else for the destination, else for a picked place; under it a bar of the next hours.
- **List** on the Navigation page: a body's regions or places, in light first (most light left
  first), then dark (first to get light first), with a kind filter and search.

It needs no `/showlocation` for a picked place, so it works before everything else here. Its error is
small: 0.34 degrees of turn is 8 seconds at Hurston. The picture's eight Nyx I regions agree with our
maths to about half a minute if its clock was US Pacific time. That is agreement with another tool,
**not a check in the game**: time one sunset on Nyx I (it also checks step 0b's offset). Hills, height
and twilight are left out, so say "about". Levski and Fuego: no day and night to show.

**As built (2026-12-27, branch `feat/timer-daylight-parts`):** the widget, as the Designer part **Light
at a place** (kind `daylight`, `DaylightElement.svelte`, words in `lib/designer/daylightPart.ts`,
built-in panel `builtin-nav-light` in the Navigation group). Signal catalogue version 7 adds `nav.sun`
(dark / light), `nav.sun.rise` and `nav.sun.set` (the next moments, to the second) and `nav.sun.day`
(the day's length in seconds), worked out by the guide thread (`navlive::sun_at`) for the
**destination**, with or without a fix. They are identity class like `nav.dest`: the same switches
show them (cockpit, paired devices, over the game), and a stream or OBS page drops the part and the
values. The part reads "Light, 36 min left" or "Night, 1 h 12 min until sunrise" (counted down by the
screen's clock), the place, and a bar of the next hours (up to 12) with the lit stretches; "Always
light" or "Always dark" where the sun does not cross the horizon; "No day and night here" inside
(Levski); "Pick a destination" without one. Over the live game it draws nothing without a destination.
Differences from the ask: it uses the destination only, not the last fix's spot nor a place picked on
the page (that card is the page's own state, not on the bus). Not checked in the game: the timing.

## The window over the game

Now a spec of its own: [the game overlay](game-overlay.md) (#179). In short:

- Its own window: transparent, on top, no focus, clicks pass through, not in the taskbar.
  **Nothing is injected, and no game memory or picture is read.**
- It shows one of the player's #160 designs, scaled to the monitor. Cards are moved and sized in
  the Designer, not by dragging in game.
- Shown while the game runs; only while it is in front where the system can tell (Windows).
- Show and hide by `--overlay toggle`, bound to a desktop shortcut or a Stream Deck key. No key of
  its own yet.
- One switch, not a plugin of its own for now (it changes "Shape" above).

| System | Route | State (2026-12-26) |
|---|---|---|
| KDE Plasma, Wayland (owner's PC) | layer-shell surface, overlay layer, empty input area | window proven in an off-screen KWin 6.8; not yet with the game or the real GPU |
| The same, without gtk-layer-shell | a KWin rule the player installs by a button | proven the same way |
| wlroots desktops | layer-shell | not tried |
| Windows 10, 11; X11 | Tauri window with click-through | written, never run |
| GNOME, Wayland | none | not possible; use phone, Edge or OBS |

**Rules of the game: unknown.** No statement from Cloud Imperium about overlays was found; its
thread and support page could not be read. Read the
["External Cockpit Instrumentation" thread](https://robertsspaceindustries.com/spectrum/community/SC/forum/50259/thread/developer-clarification-please-external-cockpit-in)
in a browser before release. Another tool doing it is not permission.

## Over the game (2.2)

Owner ask (2026-12-26): "do we have an overlay or anything for finding a location like mapping yet?",
wanted in 2.2. **Built** on `local/2.2`: the Navigation parts are parts of the [game
overlay](game-overlay.md) like any other.

**As built (2026-12-27, on `local/2.2`):**

- **Parts over the game:** heading strip, Way to a place and planet radar, behind **Show my position
  over the game**. The game overlay page keeps the `nav.*` values the app sends; the OBS design page
  still drops them (`panelOverlay.ts`, fix of 2026-12-27: before it, every part said "Position is
  hidden" with the switch on).
- **Hide rules over the live game:** a part whose position is hidden draws nothing; the strip and
  Way to a place draw nothing while no destination is picked; the radar draws nothing without a fix
  (details below, `navGone`).
- **Arrival:** guidance ends by itself near the place. The distance is the plugin's option **Stop
  guiding when this close** (Off, 500 m, 1 km, 2 km, 5 km; default 2 km) under Settings > Add-ons >
  Plugins > Navigation; see "How the guidance works". After it ends the way parts draw nothing,
  because there is no destination.
- **Not checked yet:** the parts over the real game, and the arrival stop in a real flight.

**What 2.2 ships**

| Part | Built-in panel | Shows |
|---|---|---|
| Heading strip | `builtin-nav-strip` | A compass scale with the destination on it, then the turn, distance, time and height |
| Way to a place | `builtin-nav-way` (new) | The same in words only (`nav_strip` with `plain`): destination, turn or bearing, distance, time to go |
| Planet radar | `builtin-nav-radar` | The destination and up to six places around you, range rings, heading up |

- **Parts list.** All three are in the **Navigation** group of the Parts list, in the overlay editor and in
  Build on screen's drawer alike (`partList.ts`, the same list); each row says "Over the game; never on a
  stream". They scale, take show rules and the Build on screen inspector like any part.
- **Made-up values.** The editor's previews and Build on screen draw a made-up way (`mockWay`); a **Preview**
  of the game overlay does too (`nav_sample_values`), but only with the switch below on, so a Preview tells
  the truth about what the window will show.
- **States** (`nav.ts` `stripOf`, the same for both strips): no fix: "Type /showlocation", "No fix yet: type
  it in the game's chat"; a fix too old to follow: "Type /showlocation again" with the last distance (≈);
  on the way: turn, distance, time; within 500 m in a straight line: "You are there"; not
  allowed here: "Position is hidden".
- **Ready-made overlay** "Navigation": the strip at the top, the radar at the lower right. Its text says it
  is for the game overlay; a stream leaves both parts out.

**Privacy: who sees the position.** It follows "`nav.*` signals" above: masked by default, an own grant
per place, never on a stream, never sent to the relay.

| Sink | Gets the position | How |
|---|---|---|
| The game overlay | Only with **Show my position over the game** on (and the plugin) | `PanelPrivacy::position` keeps the two kinds and lets `nav.*` pass; the values come from `telemetry_position_values(Show::Overlay)`, empty without the switch |
| Cockpit, display window | Only with **Show my position on this PC's cockpit** | as before |
| Paired devices (LAN) | Only with **Show my position on paired devices** | as before |
| Stream overlay, OBS design pages | Never | `position: false` for every source and design as read; the parts are dropped |
| Relay | Never | no field of its allowlist names it (`filter.rs` test with every group on) |
| Bridge, MCP, lights, other plugins | Never | identity class; no manifest names `nav.` |

- **A switch of its own**, not the cockpit's: the game overlay is on the player's own screen, but a screen
  capture of that monitor shows it (the Game overlay page says so for teammates and CrimeStat already). A
  streamer who shows the way on a second-monitor cockpit has not agreed to have it on the captured
  monitor.
- Over the game a readout or rule bound to `nav.*` reads it too (the cockpit's rule); every other identity
  signal stays "Not shown here".
- "Hidden until you show your position" stays: without the switch the parts are drawn and say **Position is
  hidden**, with Settings > Add-ons > Plugins > Navigation under it (over the game: ": Show my position over
  the game" too). Over the live game a hidden part draws nothing; its Preview shows it with that line. Over
  the live game the strip (and "Way to a place") also draws nothing while no destination is picked, the
  radar while there is no fix; with a destination and no fix the strip keeps "No fix yet". Such a part
  has no title and no plate unless its panel has a title of the player's own (`nav.ts` `navGone`,
  `ownNavTitle`).

**Setting a destination without leaving the game.** What is possible with what exists:

- The destination is picked on the Navigation page (or from a Lab link's card), so once in the app window.
  It then stays while Navigation is on: across quantum jumps, respawns, servers and lost fixes (tested). After
  that everything happens in the game: `/showlocation`, read from the clipboard under the
  [clipboard rule](#clipboard-rule), unchanged.
- **Not possible:** picking a place in the game. The game gives no position in its telemetry and the app
  presses nothing in it. The destination is **not saved** across a restart of the app or the plugin: where
  the player wants to go is private like the position (`only_the_correction_is_saved_and_it_comes_back`).
  Choosing one from a phone, the tray or a key: not in 2.2.

**Unverified:** Nyx I's turn offset is still unchecked in the game (step 0b), so the way can be some km to
the side until **I am here**; the parts have not been seen over the real game, nor captured on a real
desktop (the nested-desktop proof cannot run while the game runs).

## Build order

| Step | What | Done when |
|---|---|---|
| 0a | Window trial: done off-screen on KDE ([game overlay](game-overlay.md)); the running game and Windows are open | It stays on top, the game keeps focus and frame rate |
| 0b | Clock check: `/showlocation` parked at 2 known sites on Nyx I and 2 other unchecked bodies | Error per body written down |
| 1 | Navigation core in Rust: parser, turn clock, bearing, estimate; same answers as the Lab's on shared samples | Tests pass, no UI |
| 2 | Links both ways, for places and points; #163 id fix | Click on the Lab's map, card in the app |
| 3 | Navigation page and `nav.*`; heading strip and radar as Designer parts. **Built**, not tried in the game | Works on a cockpit, phone and Edge |
| 4 | The [game overlay](game-overlay.md); [the parts over it](#over-the-game-22). **Built**, not tried over the real game | Step 3's cards over the game |
| 5 | Snares links and cards | A plan flown from the Lab to "In position" |
| 6 | The other overlays | - |

Steps 1 to 3 are useful even if 0a fails on some desktop.

## Decisions for the owner

1. **Release.** Recommended: 2.2. #160 says "a click-through window over the game: not in 2.1", and
   step 4 needs #160's canvas. Links (step 2) could come in 2.1 with #163.
   Taken for step 3 until the owner says otherwise.
2. **Estimate between fixes on by default?** Recommended: yes when Live telemetry is on, always
   marked "≈". Built that way.
3. **Snare cards for everyone?** Recommended: yes, in the same plugin; the planner is public already.
4. ~~Site list in the app?~~ Yes (owner, 2026-12-25): "Places in the app" above.
5. **The position over the game: its own switch?** Taken (2026-12-26) as yes, off by default, so a screen
   capture never shows it without a choice made for that place. The owner may fold it into the cockpit's.
