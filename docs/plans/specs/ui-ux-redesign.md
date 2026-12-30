---
title: "UI/UX redesign: research and proposal"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-27
---

# UI/UX redesign: research and proposal

A pass over the app's interface for release 2.2: where the app is today, what the research found,
the direction the owner chose, what a mock already shows, and what is still open.

Owner's brief (2026-12-26): more intuitive first, then "fancy but clean". Fewer animations. No game
art in the app. The app keeps its own look: "use our logos and stylings".

## 1. Where the app is today (branch local/2.2)

From a read of `app/src/lib/nav.ts` and `app/src/App.svelte` on local/2.2, 2026-12-26. Tauri 2,
Svelte 5, Tailwind 4, shadcn-svelte on bits-ui, lucide icons. There is no router: `app.screen`
picks the page in `App.svelte`.

**Shell.** A sidebar on the left, a header over the page, the page, and a thin footer. The command
palette (Ctrl+K) finds pages, commands and shops.

**Sidebar groups**, by what the player is there to do:

| Group | Pages |
|---|---|
| (none) | Home |
| Game text | Enhancements, Strings, Patches, Backups |
| My stuff | Ships, Blueprints |
| Game data | Shops, Commodities, Mining, Loot, Wikelo, and Navigation while its plugin is on |
| Live | Live telemetry, Missions & stats, Sharing (Programs on this PC, Team relay, Phone or tablet) |
| Overlays & screens | Designer, Game overlay, Stream overlay, Cockpits |
| Devices | Lights and Joysticks, each while its plugin is on |
| Dev | Explorer, Datasets, Diff, Files, only in Developer mode |
| App | Activity, Settings |

- A thing that is off is not listed, except Game overlay and Stream overlay, which stay and say
  "off". While Live telemetry is off, Live and Overlays & screens leave the sidebar; the palette
  still reaches Live telemetry, whose page says how to turn it on.
- Alt+1 to Alt+9 cover Home, the Game text and My stuff pages, Activity and Settings. Game data
  pages have no shortcut. In Developer mode Alt+9 opens the Explorer and Settings moves to Alt+0.
- Commodities and Mining are one screen on two tabs. Live telemetry and Missions & stats are one
  screen on two tabs.

**Header.** Page title and description, the channel switch, the Applied pill and the Apply button
on every page, also on pages that never write game text.

**Footer.** Channel and build, the Data.p4k date and the game data state, in small mono type.

**Already in good shape**

- Motion is light: nearly all of it is `animate-spin` and `animate-pulse`. No motion library, no
  scanlines, no parallax. A global `prefers-reduced-motion` clamp exists.
- No game art ships. Logo and icons are StarOrg's own, alert tones are WebAudio beeps, and game
  textures, sounds and models are only read from the player's own `Data.p4k` in Developer mode.
- Accessibility basics: skip link, live region, labelled icon buttons, roving focus in the sidebar.

**What holds it back** (from the first read; not all re-checked on local/2.2)

| Area | Finding |
|---|---|
| Navigation | Nine groups in one long sidebar. Groups come and go with plugins and Live telemetry. |
| Shortcuts | Game data has none; Alt+9 changes meaning with Developer mode. |
| Search | The palette finds pages, commands and shops, not items, ships or commodities. |
| Apply flow | Enhancements has Save, Save & apply and Revert; the header has the Applied pill and Apply. Five controls for one idea. |
| Settings | One long scroll of cards and about 30 switches. |
| Dense screens | Enhancements has 28 switches. Several screens are 700 to 990 lines with many modes. |
| Components | No shared Tabs, Table or page layout; hand-built copies in several screens. |
| Type and tokens | Pixel type sizes in markup (10.5 to 13 px); no spacing or shadow scale; no contrast test. |

## 2. What the research found

Research only. Nothing from it is adopted as the app's skin (section 3).

### 2.1 An outside design system for game companion tools

The owner linked a token and component set made for tools that sit beside or over the game. Rules
worth learning from, in our own look:

- One accent, used sparingly; lines inside a panel are the accent at low alpha, not white.
- Values in a mono face with tabular numbers; labels in a condensed or caps face.
- A 4 px grid and a short type scale.
- Motion in three durations, all 0 ms under reduced motion. Nothing moves on its own.
- Every text and edge pair measured for WCAG 2.2 AA; a focus ring that is never mistaken for
  selection.
- State styled from ARIA attributes (`aria-current`, `aria-selected`), not from classes.
- Opaque surfaces for windows with no game behind them; glass only over the game.

It ships no icons, logo or game art. Its reuse terms were not stated in the files read.

### 2.2 Cockpit companion apps

Seen in screenshots of a current touch-screen telemetry companion:

- A top tab bar named after what the player is doing, with an option to switch tab by game state.
- A grid of small panels, each a caps label, one large figure and one thin meter.
- A status strip at the bottom: one plain sentence on the left, small state chips, session data on
  the right.
- "Edit panels": hide a panel and the rest grow. Any tab can become its own window.
- Lookup screens as columns read left to right: list, item, recipe, where to get it, my list.
- One accent, one warm colour for "tracked" or "mine", thin lines, nothing that moves on its own.

### 2.3 Other tools and guidance

| Pattern | Seen in | Source |
|---|---|---|
| Card per component family, swap dialog with stat deltas, specs in a side drawer, searchable patch changelog, share links | A loadout builder's 2026 rebuild | [creator's post](https://robertsspaceindustries.com/community-hub/post/erkul-games-v5-is-live-rebuilt-from-scratch-QROqJdaByqXYJ) |
| Hotkey popup that closes when the mouse leaves, a second hotkey to pin it, risky hotkeys unbound by default | Exiled Exchange 2 | [quick start](https://kvan7.github.io/Exiled-Exchange-2/quick-start) |
| Typed filter syntax with saved searches | Destiny Item Manager | [site](https://destinyitemmanager.com) (summary only) |
| Theme from base, accent and contrast; accent used sparingly; sidebar cut down for noise | Linear | [redesign write-up](https://linear.app/now/how-we-redesigned-the-linear-ui) |
| Motion must be functional; offer a no-motion setting | Fluent 2 | [motion](https://fluent2.microsoft.design/motion) |
| 100 to 400 ms; the more often seen, the shorter | NN/g | [animation duration](https://www.nngroup.com/articles/animation-duration/) |
| Translucent panels make contrast unreliable; give a solid fallback | NN/g | [glassmorphism](https://www.nngroup.com/articles/glassmorphism/) |

Not verified: most Star Citizen tool sites are single-page apps that returned no content, so their
navigation and search were not studied.

### 2.4 Sources

- The app: `app/src/lib/nav.ts`, `app/src/App.svelte`, `app/src/app.css`, `app/src/shadcn.css`,
  `app/src/components/`, v1 spec section 9, screenshots in `docs/assets/screenshots/`.
- The outside design system: its README, adoption, contrast and token files, read 2026-12-26.
- Web pages linked in 2.3, read 2026-12-26, plus
  [WCAG: animation from interactions](https://w3c.github.io/wcag/understanding/animation-from-interactions)
  and the [RSI Fankit page](https://robertsspaceindustries.com/fankit).

## 3. Direction and rules

Target: release 2.2. Intuitive first; looks second.

### 3.1 The look stays ours

- Own logo and icons. Orbitron for headings, caps labels and the large figure of a Home reading;
  Inter for text and other figures; JetBrains Mono where mono is used today.
- The two-corner chamfer, the accent glow and the tokens in `app/src/app.css`. New shell styles
  use those tokens and add none of their own colours.
- Outside design systems are research only: no tokens, faces, corner rules or component CSS taken
  from them.
- Solid surfaces in the main window. Glass only where the game is behind (game overlay, cockpits).
- Cockpit and MFD panels (2026-12-27 refinement), styled only through the look's variables so
  every look and every player's panel gains: a tile's title sits over a hairline of the edge led by
  a short accent stroke; one type scale for every element kind (label, value, unit by the look's
  sizes times `m` / `l` / `xl`; a lamp's words never grow with its cell, they only shrink to fit,
  11 px least); bars, level rows and progress tracks are thin tracks with a hairline and a fill
  whose leading end is marked; done steps are a quiet trail and only the lit step is filled; a
  key with only its name gets a face of its own (name over a short accent stroke). A message line
  with no title is drawn bare, a stack of messages included.

### 3.2 Structure

- **Top section tabs.** One tab per group, across the top, with the app logo on the left and a
  search box on the right. A tab opens the page of that group last open, else its first page.
- **Search.** The top search opens the palette (Ctrl+K): every page and command, later game data.
- **Sidebar scoped to the section.** It lists only the pages of the open tab. A section with one
  page has no sidebar.
- **Home readings.** Home opens on a row of readings for the channel: state, strings changed,
  warnings, game build. Each is a caps label, one large figure and one line of note.
- **Status sentence in the footer.** The footer leads with the channel's state in one sentence and
  a tone dot, then build and dates.
- **Apply controls only where what Apply writes is changed.** The Applied pill and Apply button
  show on Home, the Game text pages, My stuff (Ships, Blueprints) and Settings, and wherever a run
  or a queued apply is under way. The channel switch shows on those pages and on the pages that
  read or act on one channel: Game data, Developer and Devices (Joysticks reads whether the game
  runs; Settings signs in and syncs per channel).
- **Make / Arrange / Show.** A steps strip above the pages of Overlays & screens: Make (panels,
  looks, alerts), Arrange (panels on a screen or an overlay), Show (second screen, over the game,
  on stream). Not a wizard: any step opens at any time.
- **StarOrg cockpit look.** A built-in look named StarOrg, in the app's own colours, cut corners,
  Orbitron names and Inter figures, offered as a theme for cockpits and overlays. The default look
  stays Clean.

### 3.3 Intuitive by task

Judged by tasks, not by looks. A player new to the app should finish each without the guide.

| Task | Today | Target |
|---|---|---|
| Get stats into item names | Wizard, or 28 switches, Save, then Apply in the header | Pick a preset, see the preview, press the one button the page offers |
| Know if the game has my changes | Pill, Home card, footer: three places | One sentence, the same words on Home and in the footer |
| Find where to get an item | Pick the right screen first, then search | Type the name in the top search |
| Undo everything | Home > Remove changes, or Backups | One "Remove changes" action; Backups says what each restore does |
| Change one setting | Scroll a long page | Settings search, or one of a few groups |
| Turn on live telemetry | Settings, then a new group appears | Open Live; it says what it reads and offers "Turn on" |

Rules:

1. Name things in the player's words. Internal words stay out of non-developer pages.
2. One primary button per page, in the same place, saying what it does and to what.
3. Every empty, error and "off" state ends with the action that fixes it, as a button.
4. Show the result before the commit: previews next to the switches that change them.
5. Common first, the rest under "More options".
6. Explain in place: a short line under a switch; longer text one click away ("How this works").

### 3.4 Motion and game assets

Motion carries meaning or it does not happen. The app's own pages keep to hover and press
feedback, a drawer or dialog entering and leaving, a spinner while work runs and a meter following
a live value; every `animate-*` use there honours reduced motion. Cockpits, MFD panels and the
overlays (stream overlay, game overlay) go further, at the owner's ask of 2026-12-27 ("more
refined, add animations"), with one vocabulary for all of them:

| What moves | How long | Curve | What may move |
|---|---|---|---|
| A state changing (press, lamp, key, tone, a cell lighting) | 120 ms | `cubic-bezier(0.2, 0, 0, 1)` | colour, opacity, transform |
| A streamed level (bar, needle, compass, tape, meter) | 200 ms | `linear` | transform only |
| A level drawn by a dash or a clip (ring, gauge arc, team bar, quantum ring) | 160 ms | `steps(3, end)` | `stroke-dasharray`, `stroke-dashoffset`, `clip-path` |
| A message changing (cross-fade), a part or an alert card coming in | 240 ms | `cubic-bezier(0.2, 0, 0, 1)` | opacity, transform |
| Anything leaving | 180 ms | `ease-out` | opacity, transform |
| A flash (a lamp turning worse, a shield face hit) | 700 ms, once, then a 3 s hold (no second flash for the same lamp; a shield face at most once in 2 s) | `ease-out` | opacity |
| A critical pulse (a danger message, a LOW meter, a critical alert card) | 1.4 s, three beats, then steady | `ease-in-out` | opacity and transform of an added ring or layer |

- **Where the timings live.** Cockpit panels: `--panel-ease`, `--panel-fast` (120 ms),
  `--panel-base` (200 ms) with `--panel-follow` (linear), `--panel-tick` (160 ms) with
  `--panel-step` (`steps(3, end)`), `--panel-slow` (240 ms), `--panel-flash` (700 ms) and
  `--panel-pulse` (1.4 s) on `.cp` (`customPanel.css`). Stream overlay: the same values as
  `--ov-*` in `overlay.css` and the card and part timings in `lib/overlay/motion.ts`, which take
  `MOTION` from `lib/motion.ts` (the shell's). Build on screen: `--arr-fast` and `--arr-ease`
  (`ArrangeLayer.svelte`), the same 120 ms and curve.
- **Cheap beside a running game.** Live values arrive five times a second. A transform moves a
  layer without painting, so a streamed level slides evenly over about one reading and a new
  reading takes over from where it is: nothing queues. A dash or a clip repaints its shape on every
  frame it moves, so it steps (three jumps) instead of sliding. A value slides only on a change
  that is seen (`data-glide`, `lib/designer/glide.ts`), and only then is it its own layer
  (`will-change: transform` under `[data-glide]`, never all the time). Nothing lays the page out
  again on a frame; no box-shadow, blur or filter on the move (a glow is a layer drawn once whose
  opacity changes). Numbers use tabular figures and change at once, never digit by digit.
- **Emphasis adds, never dims.** A critical pulse swells a ring or brightens a layer over the
  resting look for three beats and then holds that look; the mark itself never fades. A lamp that
  turns worse is washed once and not again within 3 s while its tone hovers on a limit
  (`RISE_HOLD_MS`); a shield face flashes at most once in 2 s however often it drops
  (`gateHits`). An alert card coming in is drawn over the cards it
  pushes aside.
- **Nothing moves when a page or an overlay opens**, or when a stack turns over; no idle loops,
  shimmer or parallax. The endless motion kept says a state that lasts: the striped edge of a key
  on its way and the blinking edge of a new team call, both stopped over the game.
- **Off means off.** The system's reduce motion, a look with `motion: none`, the overlay's
  `anim=off` and performance mode set every timing to none: zero running animations, and every
  state is still shown at once. Over the game the endless ones stand still too
  (`GameOverlayApp.svelte`). An OBS browser source animates no blur, filter or shadow.
- Checked by `tests/designerrender.test.ts` (panels), `tests/overlaymotion.test.ts` (overlay and
  Build on screen) and `tests/motion.test.ts` (shell).
- No game art: no CIG logos, fonts, ship art, UI art, audio or video in the app, its docs, site or
  store listing. Ships and items are shown with text, stats and our own icons.
- Texture, sound and model previews stay in Developer mode, read from the player's install, never
  bundled or uploaded.
- About carries the unofficial-fan notice; copy the exact wording from the Fankit page before
  release.

## 4. What is built in the mock

A mock on branch `mock/ui-redesign` (worktree `starorg-codex-ui-mock`, based on local/2.2),
uncommitted and still changing. It reuses the existing nav groups; `nav.ts` is unchanged.

- **Top bar** (`TopBar.svelte`): logo, the section tabs, a search button with its shortcut. The
  open tab is lit from below in the accent. Below 1280 px the search is an icon and below 1100 px
  the tabs sit closer; when they still do not fit, the strip scrolls, keeps the open tab in view
  and fades on the cut side. The Overlays & screens tab carries a dot while assistant drafts wait
  in Cockpits.
- **Scoped sidebar**: the existing sidebar gains a scoped mode that shows only the open group's
  pages, with no title (the open tab names the section). It is hidden for a group of one page.
  As built: its right edge is a drag handle (a keyboard separator too), 180 to 400 px, at most 40%
  of the window and never leaving the page under 560 px, 208 px by default (double-click), kept
  in `starorg:sidebar` (`lib/sidebarWidth.ts`). A cog in its foot opens Settings, also as icons.
- **Header**: Apply controls on Home, Game text, My stuff, Settings and during a run; channel
  switch on those and on Game data, Developer and Devices (see 3.2).
- **Home readings**: four reading tiles above the status card, in the chamfer and the tone colours.
- **Footer**: the status sentence with a tone dot comes first.
- **Steps strip** (`FlowStrip.svelte`, `flow.svelte.ts`): Make, Arrange, Show above Overlays &
  screens pages. It follows the Designer's open tab and can switch it. Focus shows as a ring,
  apart from the open step's glow.
- **Designer tabs under the strip** (`DesignerScreen.svelte`, `lib/designer/flow.ts`, tested in
  `tests/designerflow.test.ts`): the tab row shows only the open step's tabs (Make: Panels, Looks,
  Alerts; Arrange: Screens, Overlays), and a step reopens the tab last open in it. Notifications is
  now labelled Alerts (the id stays `notifications`). Built, pending owner OK.
- **StarOrg look** (`looks/starorg.ts`): a built-in cockpit look in the app's colours, marked as a
  theme. Not the default.
- **Shell styles** (`styles/shell.css`): top tabs, search, tiles, status strip and steps, on
  app.css tokens only.
- **Live telemetry** (`TelemetryScreen.svelte`, `QuickBar.svelte`): one status row (states left,
  actions right). The privacy note is folded under "How this works" while nothing leaves the PC,
  and shown in full while the relay or LAN view sends. The quick bar above the tabs is brief (one
  short reason) with a "Why?" button that shows the whole sentence.
- **Stream overlay** (`OverlaySection.svelte`): reordered, the port moved down, the notes folded.
- **Game overlay** (`GameOverlaySection.svelte`): the KWin card moved below "Which overlay"; the
  switch has a short hint with the rest under "How this works".
- **Cockpits** (`ReadyMade.svelte`, `CockpitsScreen.svelte`): a ready-made cockpit's facts as small
  chips; the ready-made heading line is hidden where the page says it once in its own intro.
- Small changes: Designer panel cards scale small panels up so cards fill alike.

## 5. What is still open

- **Change bar.** One bar to replace Save, Save & apply, Revert, the Applied pill and Apply, with
  three states: unsaved changes, saved but not in the game, game matches.
- **Live while telemetry is off.** Whether the Live tab is listed and opens on a "Turn on" page,
  rather than leaving the tabs.
- **Search over game data.** Items, ships, commodities and blueprints in the top search.
- **Live telemetry page layout.** Readings grid and which panels show first (the status row and
  the brief quick bar are built).
- **Privacy note while sharing.** The mock shows it in full while data leaves the PC; owner to
  confirm that, or keep it folded with only the relay pill.
- **Apply on Blueprints and Settings.** The mock shows the header Apply there, as their copy points
  at it; the other way is an Apply button in those cards with reworded copy.
- **Default cockpit look.** Clean or StarOrg.
- **First run and screens.** Its own spec: [Setup: one wizard for every feature](feature-setup.md).
- **Not yet checked on the mock:** light theme, narrow windows, keyboard scripts in
  `app/scripts/`, type-check, and Rust tests (the mock touches the generated ready-made designs
  file in `starorg-mcp`).

## 6. Phases to ship in 2.2

Each phase leaves the app shippable. Before and after screenshots from
`app/scripts/render-screens.cjs`.

| Phase | Work | Risk |
|---|---|---|
| 1. Shell | Top tabs, search button, scoped sidebar, header rules, footer sentence, Home readings. Keyboard scripts and user guide follow. | Medium: every page's frame changes |
| 2. Overlays & screens | Steps strip; StarOrg look as a theme; decide the Designer tabs. | Low to medium |
| 3. Change bar | One bar for save and apply on the Game text pages. | Medium: touches the apply flow |
| 4. States and primitives | Shared Tabs, Table, page header, one Empty, Loading and Error; "off" pages with a "Turn on" button. | Medium: many files |
| 5. Checks and closeout | Light theme, narrow windows, reduced motion, contrast test, type-check, Rust tests; user guide, screenshots, changelog; v1 spec section 9 rewritten from the result. | Low |

Search over game data and a Live telemetry layout are their own items; they ship in 2.2 only if
ready.

## 7. Decisions still needed from the owner

1. Change bar: build it for 2.2, or keep today's buttons with only the header rule.
2. Live while telemetry is off: keep it as a tab that opens on "Turn on", or leave it out.
3. Designer: keep the tabs under the strip, filtered by step, as built; or merge them further.
4. Default cockpit look: keep Clean, or switch to StarOrg.
5. Search over game data: part of 2.2, or later.
6. Privacy note on Live telemetry while sharing: shown in full (as built), or folded.
7. Apply on Blueprints and Settings: the header button (as built), or one in their own cards.
