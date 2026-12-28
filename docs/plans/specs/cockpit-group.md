---
title: Cockpit group in the sidebar
tags: [docs, plans, specs]
status: done
updated: 2026-12-25
---

# Cockpit group in the sidebar

Owner ask (2026-12-21, a screenshot of the sidebar's CUSTOMIZE / GAME / DEV / APP groups with
Live telemetry under GAME): a new sidebar group **Cockpit** between Game and Dev, with four
pages: Live telemetry (out of Game, keeps the Exp badge, keeps Now and Actions), Missions &
stats (the Missions, Session, Stats and Recordings tabs move there, same components, no state
copies, the remembered tab migrated), Sharing (Bridge, Relay, LAN view with pairing and QR, and
a placeholder line for an OBS overlay) and Display window (open and configure the telemetry
display window: monitor, Windowed / Borderless / Fullscreen, what it shows).

User-facing: [user guide, The sidebar](../../user-guide.md#the-sidebar).

## Sidebar groups by task (2.2, owner, 2026-12-26)

The Cockpit group had become a catch-all. The sidebar is regrouped by what the player is there to
do. Where a section below says something else about the sidebar, this one is right; the pages
themselves, their ids and what they do off did not change.

One list, top to bottom (`navGroups` in `app/src/lib/nav.ts`):

| Group (`id`) | Pages |
|---|---|
| no heading | Home |
| Game text (`text`) | Enhancements, Strings, Patches, Backups (from App; keeps Alt+7) |
| My stuff (`mine`) | Ships, Blueprints |
| Game data (`data`) | Shops, Commodities, Mining, Loot, Wikelo, Navigation while its plugin is on |
| Live (`live`) | Live telemetry, Missions & stats, Sharing > Programs on this PC, Team relay, Phone or tablet |
| Overlays & screens (`screens`) | Designer, Game overlay, Stream overlay, Cockpits |
| Devices (`devices`) | Lights (page id `devices`; needs Live telemetry and its plugin), Joysticks (its plugin); no group without either |
| Dev (`dev`) | as before, only in Developer mode |
| App (`app`) | Activity, Settings |

- **The exception to "nothing that is off is listed"** (that rule: owner, 2026-12-25; the exception:
  owner, 2026-12-26): Game overlay and Stream overlay are listed while Live telemetry is on even
  when they are off (`LISTED_WHILE_OFF`), dimmed, with the word "off"; as icons with a line through
  the icon and "(off)" in the name. A click opens the page. A build without the stream overlay
  (`NavParts.without`) leaves it out. While the state is not read the entry is not listed (`NavOff.unread`), so nothing says "off"
  and takes it back.
- **Live telemetry off**: Live and Overlays & screens are not in the sidebar, the Designer
  included (its page still works, from the palette's Live telemetry entry and old links). With a page
  of either on show, Live shows with the one entry Live telemetry, as the Cockpit group did.
- **Headings fold.** Each is a button with `aria-expanded`, in the same roving order as the items
  (`shownItems` gives it the key `group:<id>`; `stepTree` treats it as a branch). All are open by
  default, so the folded ones are what is kept, in a key of its own (`starorg:nav-folded`).
  `starorg:nav-open` keeps its form, and the ids of the branches there were up to 2.1. Going to a
  page unfolds its group, by the rule branches have; folded by hand with the page on show, it stays
  folded and its heading is marked. Waiting assistant drafts mark a folded heading too.
- **As icons** every top page shows; folding does not apply there.
- **Lights** is the sidebar's line, Devices stays the page's title (`NavItem.title`), and the
  palette says both: "Devices: Lights". Joysticks is no longer under it.
- **Low windows**: up to 820 px high the rows are 28 px instead of 32 (not on touch screens).

## Built so far

2.0 (2026-12-24, owner: "tree it more", also for Sharing and the sidebar) replaced the flat group.
Where a section below differs, this one is right.

- **Tree** (`COCKPIT_GROUP` in `nav.ts`): `telemetry` › `tele-missions`; `tele-sharing` ›
  `share-bridge`, `share-relay`, `share-lan`; `share-overlay` on its own (owner, 2026-12-24); `tele-screens` (Cockpits) › `tele-designer`;
  `devices` only while its plugin is on. Two levels, no more. App stays
  flat (two short entries read better than a branch). A way of sharing this build does not have is
  left out (`CockpitParts.without`).
- **Sidebar** (`Sidebar.svelte`): a parent opens its own page; a separate arrow opens or closes its
  branch (`starorg:nav-open`). Going to a page opens its branch before the paint. Buttons in nested
  lists with `aria-expanded` on the arrow, not `role=tree`; one tab stop, keys from `stepTree`
  (`lib/navTree.ts`, shared with the Settings tree) over `shownItems`. Collapsed: parents only, their
  pages in a menu on click (also with Enter or Space). What is off is not listed (owner, 2026-12-25;
  `sidebarGroups`), but for the page on show; the Sharing page lists every way, the overlay included. The list scrolls by itself; the version block stays.
- **Live telemetry off**: the sidebar has no Cockpit group (Joysticks alone while it is on); the
  palette has the one entry Live telemetry (owner, 2026-12-25). Every page of the group but the
  Designer shows `TelemetryOff.svelte` (the texts are in `lib/cockpitOff.ts`). While the status is
  not read yet nothing is drawn, so nothing goes from on to off.
- **Sharing** (`SharingScreen.svelte`): four rows, the stream overlay last, with a state and one line (`lib/share.ts`,
  `stores/shareState`). Each page is `SharePage.svelte` with the same component as in Settings. Off:
  `PluginOff` for the bridge and the relay, the switch and one line for LAN view and the overlay.
- **Cockpits** (`CockpitsScreen.svelte`, page id `tele-screens`; owner, 2026-12-24: "make it more
  streamlined") took in Screens, Display window and most of Cockpit view:
  - `OpenNow.svelte`: the open displays (screen picker, mode, monitor, Close), Close all, Save as a
    set, the sets as buttons.
  - The gallery: yours, `ReadyMade.svelte`, `PackScreens.svelte` (both take the card's buttons as
    a snippet), Classic pages last. `OpenOn.svelte` is a card's **Open** (own display, or to the
    front; all in use: the menu asks which to replace) and **Open on…** (display 1 to 3, this
    window, `devicesFor` phones and tablets, Edit, Duplicate).
  - `DisplaySettings.svelte` (the former Display window page), closed by default.
  - `tele-view` (Cockpit view) stays a page, not listed: `parentOf` is Cockpits, the sidebar marks
    Cockpits, **Back to Cockpits** leads back. With nothing to show it goes to Cockpits.
  - `landingOf` maps the older id `tele-display` to Cockpits with Display settings open, for
    `?screen=` and `app.go`.
- **What a display opens with** (`firstOpen` in `lib/displaySets.ts`, asked by the button, the menu
  and the open with the game): a stored screen, or `starorg.cockpit.<window>.chosen` = `1` (written
  with every choice, also Classic pages and a set's line), stays. Neither: Full dashboard, stored
  like a pick; when the display was open before (it wrote `starorg.telemetry.display.shown`, which only an open
  display does, from 1.12), a toast says so, once, and stays until dismissed. Display settings shows
  what a display opens with (`opensWith`), so Classic pages is a pick there. A
  stored nothing still means the classic pages for a chosen display, a set and a device.
- Every older id, `?screen=` value and open link still names its page (`tests/nav.test.ts`). The
  palette names the parent ("Sharing: Team relay", `fullLabel`).

## Sidebar

- `app/src/lib/nav.ts`: `COCKPIT_GROUP` (label `Cockpit`) with `telemetry` (Live telemetry,
  badge Experimental), `tele-missions`, `tele-sharing`, `tele-display`; no Alt keys.
  `navGroups(dev, telemetry)` puts it after Game and before Dev, only while Live telemetry is
  on (the same gate the Live telemetry item had). `isCockpitScreen`, `isTelemetryScreen`.
- `App.svelte`: a Cockpit page while Live telemetry is off routes to Home (after the status is
  read, as before). Live telemetry and Missions & stats are ONE `{#if}` branch mounting ONE
  `TelemetryScreen` with `page="live" | "missions"`: moving between them keeps the screen, its
  stream, its view state (`createTelemetryView`) and the badges' "seen" marks.
- `Sidebar.svelte`: icons Gauge, ClipboardList, Share2, MonitorUp (the rail shows them; each
  button's name and title come from the label as for every item). Each group's list carries
  the group's name (`aria-label`) for screen readers, which the rail otherwise only shows as a
  line. The palette (Ctrl+K) lists the pages from `navGroups` as before.

## Tabs and the remembered tab

- `lib/telemetry.ts`: `PAGE_TABS` (`live`: now, actions; `missions`: missions, events,
  stats, recordings), `pageOfTab`, `tabsOf`, `parsePageTab`, `stepTab(tab, dir, tabs)`,
  `PAGE_SCREEN`, `PAGE_TABS_LABEL`. Ids, labels, badges, sections and "Not active" rows are
  unchanged (`TELEMETRY_TABS`, `SECTION_TAB`, `rowsForTab`, `tabBadges`).
- Keys: Live keeps `starorg.telemetry.tab`; Missions & stats has
  `starorg.telemetry.missions.tab`. Migration (`readPageTabs` / `loadPageTabs`, run on every
  read, writes only when it moves something): a Live value naming a moved tab sets Live to
  `now` and Missions & stats to that tab, unless Missions & stats already remembers one.
- `TelemetryTabs.svelte` takes `page`: renders only that page's tabs; Left/Right/Home/End wrap
  within them; the tablist's name is "Live telemetry sections" or "Missions and stats
  sections".
- `showTab(t)` in `TelemetryScreen`: a tab of the other page selects it and goes to that page
  (`app.go`; the navigation moves focus to `<main>`): the glance bar's **Open cockpit** from
  Missions & stats, the cockpit's **Open Stats** from Live telemetry.

## Ownership: one owner per setting

| Setting | Owner (where it is saved from) | Also shown on | How |
|---|---|---|---|
| Connection, Data and recording, Alerts and sounds | Settings > Live telemetry | Quick settings drawer (some) | unchanged |
| Bridge | `BridgeSection` over `lib/stores/bridge` | Settings > Live telemetry and Cockpit > Sharing | the same component, the same store |
| LAN view (incl. pairing, QR) | `LanSection` (a titled card) and the "Pair a device" drawer (`PairDrawer`), both over `lib/stores/lan` | Settings > Live telemetry, Cockpit > Sharing, the Live page's and Sharing's "Pair a device" drawer | one store (reads Rust every 2 s while shown), one `PairingPanel` for the window and the accept prompt |
| Relay | `RelayPanel` over `lib/stores/relay` | the Live page's Relay settings drawer and Cockpit > Sharing | the same component, the same store; Settings' "Open relay settings" now opens Sharing |
| Display window mode | `DisplayModeSetting` (Rust + `starorg.telemetry.display.frame`) | Settings > Live telemetry and Cockpits > Display settings | the same component (`label` prop: "Window mode" on the page) |
| Display window monitor, fullscreen at open | Cockpits > Display settings only | Settings links there | `starorg.telemetry.display.window` (the display's own saved geometry) |
| Display window page | the display's own tabs and Cockpits > Display settings | | `starorg.telemetry.display.page`; the open display follows the `storage` event and says what it shows now under `starorg.telemetry.display.shown` (following included) |
| Display open / closed | `lib/stores/displayWin.svelte.ts` | Live page button and Cockpits | one store, refcounted follow of `telemetry_display_status` and the `telemetry-display` event |

Nothing is copied into page-local state: every page reads the store or the saved key and
writes through the same call. Settings keeps all its sections, so search (`SETTINGS_INDEX`)
and `app.settingsSection` deep links land where they did.

## Deep links that keep working

- `app.go('telemetry')` (relay join dialog: still opens the Relay drawer on Live telemetry;
  `?screen=telemetry` renders) and the new `?screen=tele-missions|tele-sharing|tele-display`.
- `settingsSection` ids (`telemetry`, `telemetry-alerts`, `telemetry-bridge`, `lan-view`,
  `tele-relay`, `tele-display-mode`, ...), and the quick settings' **All telemetry settings**.

## Display settings (`DisplaySettings.svelte`, the former Display window page)

- New command `telemetry_display_monitors` -> `DisplayMonitors { monitors: [{ name, x, y,
  width, height, scale, primary }], can_place }` (display.rs `monitor_list`, `monitors_now`;
  `can_place` false under Wayland). Mock: MOCK-MAIN 2560x1440 and MOCK-EDGE 2560x720 below it.
- Monitor pick (`chooseMonitor` in displayWindow.ts, `placeOnMonitor` in display.ts): the saved
  size (or 1920x540), no larger than the monitor, centred on it in physical px, `monitor` set
  to its name; Rust's `sanitize` keeps a position only on a current monitor, so a monitor that
  is gone falls back to centred. **Where the desktop puts it** clears position and monitor. The
  frame is written down first (`openFrame`) so a saved size never turns a first-ever display
  borderless. Locked while the window is open (it saves its own geometry as it moves) and
  under Wayland.
- **Fullscreen when it opens** sets the saved `fullscreen` flag (Rust honours it only on a
  uniquely named monitor and off Wayland, as before).
- **Page it shows** writes `starorg.telemetry.display.page` (`writePage`: cleared first when it
  already holds that page, so the `storage` event still fires after following moved the
  display without saving); DisplayApp's `storage` listener switches an open display. While the
  display is open the control shows what it shows now (`starorg.telemetry.display.shown`,
  written by the display, following included), closed the page it opens on; both keys are read
  again on every `storage` event (`pageShownOf`).

## Sharing page (`SharingScreen.svelte`)

Bridge, Relay (if `relay.available`), LAN view (if `lan.available`), then the line "OBS
overlay: planned for a later release" (no feature). Since replaced by the Stream overlay (OBS)
card (`OverlaySection.svelte`); LAN view and the overlay are in every shipped build since
2026-12-22. An intro says they are the same settings
as Settings > Live telemetry, with a link there.

**Pair a device** (if `lan.available`): a button at the top of Sharing and in the Live telemetry
strip opens a side drawer like the quick settings and relay drawers (one drawer at a time):
the QR code, the 8-character code and the link, the time left, Cancel, a device's request
with its 4-digit check (Accept / Decline), how many devices are paired and a link to the LAN
view settings. With LAN view off it first offers **Turn on LAN view** (the saved address,
automatic unless one was typed); once it listens a window opens. Closing the drawer closes the
window. On Sharing the LAN view card's own Pair button opens the same drawer.

**Privacy lines while LAN view listens.** The Live page's note (`liveNote`), the Settings rail
and tree summary (`telemetrySummary`), Online and privacy's line, Settings > Live telemetry's
intro and the Game.log lines of what a device is served (the Events panel, "Read Game.log
events", Missions, Shard history: `gamelogNote`; People are withheld from devices and keep
"Nothing leaves this PC") say paired devices on your network can view the live data, never "Nothing
leaves this PC".

## Tests and renders

- `app/tests/nav.test.ts`: group order with and without dev / telemetry, no Alt keys, labels,
  badge, deep-link ids.
- `app/tests/cockpit.test.ts`: page tabs, wrapping, parse, migration (pure and on a fake
  storage), monitor label / `monitorOf` / `placeOnMonitor`, and source checks that Sharing and
  Display window embed the same components and the open state goes through the store.
- `display.rs`: `the_monitor_list_marks_the_primary_by_place_and_mends_bad_scales`. (Tauri's
  mock runtime has no monitors, so the command itself is covered by the command-list test.)
- Renders (`app/scripts/render-screens.cjs '^cockpit'`, `SIZES=1280x800,1000x700`): Live
  telemetry expanded and collapsed sidebar, Missions & stats (Missions, Stats), Sharing (top
  and LAN pairing), Display window; light and dark.

## Not verified

- The `storage` event reaching the display window in the packaged app (WebView2, WebKitGTK):
  checked in the browser preview only.
- Monitor placement on a real multi-monitor desk (X11 and Windows).
