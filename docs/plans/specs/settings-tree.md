---
title: Settings tree, Live telemetry quick settings and the bridge's root page
tags: [docs, plans, specs]
status: active
updated: 2026-12-24
---

# Settings tree, Live telemetry quick settings and the bridge's root page

Owner ask (2026-12-21): split Settings down further, as a tree, with Live telemetry as its own
thing; give the Live telemetry page some of these settings; and the bridge's address answered
`{"detail":"Not Found"}` in a browser.

Three parts, shipped together on `feat/settings-tree`:

- **A.** The Settings rail becomes a two-level tree, and Live telemetry leaves Advanced for its
  own category.
- **B.** The Live telemetry page gets a **Telemetry settings** drawer with the settings people
  change while playing.
- **C.** The telemetry bridge answers `GET /` with a short static page.

## Built so far

2.0 (2026-12-24) moved every plugin's settings to a page of its own. Where a section below differs,
this one is right.

- **Three levels**: Add-ons › Plugins › one child per plugin, under the first plugin it needs
  (`pluginTree` in `lib/plugins.ts`, from the host's `requires`; the UI knows no parent). Packs and
  Export a pack sit beside Plugins. `visibleNodes` and `stepTree` (`lib/navTree.ts`) walk all levels;
  `starorg:settings-tree` also keeps the plugin branches.
- **Plugins** is the short nested list (`PluginsSection.svelte`). A plugin's page is
  `plugins/PluginPage.svelte`: its switch and one line while off; while on, its state and its own
  settings as closed `PluginSection`s, open only where something is needed.
- The category `telemetry` keeps LAN view, which is not a plugin, and is named **LAN view**. It has one
  section, so it is no branch in the rail (`railChildren`). The stream overlay left Settings (owner,
  2026-12-24): it is a page of its own in the sidebar, and its search entries open that (`page`). It and Advanced have one line that points to the plugin.
- **Anchors**: `plugin-<id>` is a plugin's switch. `pluginOfSection` maps every older anchor
  (`telemetry`, `tele-more`, `telemetry-alerts`, `telemetry-bridge`, `tele-relay`, `experimental`,
  `mcp-server`, ...) to the plugin's page; while the plugin is off it lands on the switch.
- Switches and their questions are one store (`stores/pluginSwitch`), the plugin list another
  (`stores/plugins`, with `loading` so nothing goes from on to off).

## A. The tree

Model: `app/src/lib/settings.ts` (`SETTINGS_CATEGORIES[].children`, `stepTree`,
`parseTreeState`, `categoryOfSection`, `revealChain`). Rail: `SettingsTree.svelte`. State:
`settingsNav` (`expanded`, persisted; `section`, scroll-spy).

Each category opens one page, as before. Its children are the sections on that page: a click
opens the page and scrolls to the section (`revealSetting`, which also flashes it and focuses
its control).

| Category (id) | Sections: child id -> DOM anchor (fallback) |
|---|---|
| Game (`game`) | `install` -> `game`, `hooks` -> `hooks`, `game-data` -> `game-data` |
| Live telemetry (`telemetry`), badge Experimental | `connection` -> `telemetry`; `data` -> `tele-more` (`telemetry`); `display` -> `tele-display-mode` (`telemetry`); `relay` -> `tele-relay` (`telemetry`; only with the relay in the build); `alerts` -> `telemetry-alerts` (`telemetry`); `bridge` -> `telemetry-bridge`; `lan` -> `lan-view` (only with LAN view in the build); `overlay` -> `stream-overlay` ("Stream overlay", every build) |
| Look and window (`look`) | `appearance` -> `appearance`, `window` -> `window` |
| Online and privacy (`online`) | `downloads` -> `network`, `starorg` -> `starorg` |
| Storage and help (`storage`) | `storage` -> `storage`, `diagnostics` -> `diagnostics` |
| Advanced (`advanced`) | `dev-mode` -> `advanced`, `mcp` -> `experimental`, `cli` -> `cli` |

Live telemetry sits second, under Game, as it does in the sidebar. It shows whether Live
telemetry is on or off, with its mode switch (Off / Metrics / Metrics + actions) first. The
page is `TelemetryCategory.svelte`: a **Connection** card (`TelemetrySection`), an **Alerts and
sounds** card (`TelemetryAlertsSection`, while a channel is offered), a headerless card with
`BridgeSection`, the **LAN view** card (`LanSection`, card `#lan-view`) and the **Stream
overlay (OBS)** card (`OverlaySection`, card `#stream-overlay`). LAN view and the overlay are
titled cards (title focusable for jumps, description) and the same components as on Cockpit >
Sharing: one card each, no copies. The overlay card shows in every build: without the
`overlay` feature it says "Not part of this build", as on Sharing, so its rail child and index
entries carry no build flag. The sections moved without changing inside: McpCard kept only the MCP
server (id `experimental`, title "Experimental"). In 2.0 that card went: the MCP server is its
row in Add-ons > Plugins (anchor `mcp-server`, rail child "Local MCP server"); the old id
`experimental` still lands there (`categoryOfSection`, `revealChain`).

Rules:

- Every index entry's `sec` is the label of a section of its category, so search results
  read "Live telemetry › Alerts and sounds" and open the right branch (tested).
- Every section has at least one index entry (tested). New entries: Channel and port, Fix the
  port, People, Shard history, Missions, Alert sounds, Mute alert sounds, Alert volume, Allow
  key presses from the bridge; Stream overlay (OBS) (anchor `overlay-on`, fallback
  `stream-overlay`), Copy an overlay URL for OBS, What the stream overlay may show
  (`sec: 'Stream overlay'`).
- Rail semantics: disclosure navigation, not `role=tree`. A category button has
  `aria-current="page"` when open; a chevron beside it has `aria-expanded` and
  `aria-controls="tree-<cat>"`; a section button has `aria-current="location"` while in view.
- Tab order: every shown node is a tab stop (category, its chevron, its sections), as plain
  disclosure navigation. No roving tabindex: without a composite role, assistive tech stays in
  browse mode and would not announce arrow keys, and a roving stop can end up on a section
  hidden in the narrow layout (no tab stop left in the rail).
- Extra keys (`stepTree`), on top of Tab: Up/Down across the shown nodes, wrapping; Right
  expands or steps into the first section; Left collapses or steps back to the category;
  Home/End; Enter/Space open.
- Expanded categories are kept in `localStorage` `starorg:settings-tree` (a JSON array), read
  when `settingsNav` is created, so the first paint is right. Default: Game only. Opening a
  category expands it; only its chevron collapses it. Junk in storage gives the default.
- Scroll-spy: a scroll listener on `#main` (one `requestAnimationFrame` per frame) marks the
  last section whose top is within 96 px of the view's top, or the last shown one at the end of
  the page. (The plan said `IntersectionObserver`; a scroll listener gives the same answer with
  sections of any height and fewer edge cases.)
- Narrow (under 640 px of the settings area): the categories as a row of chips and the open
  category's sections as a second row.
- The "Online right now" rail hides on Online and privacy and on Live telemetry; its Live
  telemetry box links to the new category.

### Deep links

`app.settingsSection = id` then `app.go('settings')`: SettingsScreen opens
`categoryOfSection(id)` (child anchors, then aliases, then the index). App.svelte then jumps to
a card (title focused) or, for a row inside a card, calls `revealSetting` (scroll, flash,
focus, following fallbacks).

| Value | Category | Callers |
|---|---|---|
| `network` | online | Patches, Commodities, Datasets, RepoAddDialog, Diff, Enhancements, Shops, PrivacyDialog, patchReposNotice, SettingsRail |
| `game-data` | game | prebuiltNotice |
| `net-starorg` | online | StarOrgCard |
| `dev-mode` | advanced | HiddenDevNote |
| `experimental` | advanced | (the MCP card; kept) |
| `telemetry` | telemetry | TelemetryScreen `openSettings` (full empty, cockpit, Not active list, Stats), ActionsPanel, RelayJoinDialog, quick settings |
| `tele-more` | telemetry | RecordingsPanel |
| `telemetry-alerts` | telemetry | AlertsPanel |
| `tele-sounds-h`, `bridge-keys`, `lan-view`, `stream-overlay` | telemetry | quick settings links (`lan-view` also PairDrawer) |
| `live-telemetry`, `telemetry-on`, `telemetry-notifications`, `telemetry-bridge` | telemetry (was advanced) | aliases, so stale callers still land |

`telemetry-relay` (`RELAY_SECTION`) is the Live page's relay drawer, not a Settings id.

## B. Telemetry settings on the Live telemetry page

The status strip gets **Telemetry settings** (sliders icon, `aria-expanded`, `aria-controls`)
after Mute. It opens `QuickSettingsDrawer`, on the same shell as the relay drawer
(`SideDrawer.svelte`, extracted from `RelayDrawer`: docked when wide, a modal overlay when
narrow, Esc, focus return). Only one drawer at a time: opening one closes the other, and the
page reserves the wider of the two.

`QuickSettingsPanel.svelte` holds no state of its own:

- **Notifications** Off / In app / In app + sound (`NOTIFICATION_MODES`, shared with
  TelemetryAlertsSection) -> `telemetryAlerts.save`.
- With sound: **Mute** (`telemetryAlerts.toggleMute`, the strip button's call), **Critical
  alerts only** and the master **Volume** (shown while dragging, saved on release) ->
  `telemetryAlerts.saveSounds`; a link to Alert sounds in Settings.
- **Telemetry bridge**: the serve switch and **Allow key presses from the bridge**, with
  `BRIDGE_WARNING`, `TRIGGERS_WARNING`, the status badge and `triggersNote`; a link to the
  dangerous actions in Settings. The state is the new shared store
  `lib/stores/bridge.svelte.ts` (`watch` is a counted 2 s poll; `save` and `saveKeys` moved
  from BridgeSection unchanged, toasts included). BridgeSection's markup is unchanged.
- **LAN view** (only while `lan.available`): the switch (`lan.configure` with the saved
  address and port), one status line (`lanStatusLine`: Off / Listening at address:port /
  Waiting / Not listening with `lanStateText`, plus the PC's error line), the paired count
  (`pairedText`), **Pair a device** (sets `telePanels.pairOpen` and opens a pairing window
  when listening; the page then closes this drawer, so the pairing drawer replaces it) and a
  link to the LAN view card (`lan-view`).
- **Stream overlay** (only while `overlay.available`): the switch (`overlay.configure` with the
  saved port), one status line (`overlayStatusLine`, `lib/overlayCard.ts`), an **Overlay**
  select and **Copy browser source link** (the view's `url`, through `overlay.copy`, the same
  call as the card's Copy OBS URL) with its size, and a link to the overlay card
  (`stream-overlay`).
- **Telemetry display**: Open / Close (`displayWin.toggle`, the strip button's store), **Open
  it when the game starts** (`autoOpenSetting.set('open')`, as Cockpits > Display settings),
  **Window mode** (`DisplayModeSetting` with `stack`: the choice under the text) and a link to
  Cockpits > Display settings (monitor, first page, the rest of auto-open).
- **All telemetry settings** -> Settings -> Live telemetry.

Order: Notifications, LAN view, Stream overlay, Telemetry display, Telemetry bridge. The panel
counts a watch on `lan`, `overlay`, `displayWin` and `bridge` while open. Only one drawer at a
time still holds: TelemetryScreen closes the other two when one opens (quick settings, relay,
pairing).

Not in the panel: the mode and the channel (they change `USER.cfg` and ask first); LAN view's
address and port; the overlay's port, overlays, look and privacy switches; the display's
monitor and first page.

## C. The bridge's root page

`GET /` answers `ROOT_PAGE` (`app/src-tauri/src/bridge.rs`) with `Reply::html` from
`crates/starorg-bridge`: `Content-Type: text/html; charset=utf-8`,
`Content-Security-Policy: default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
`X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`,
`Cross-Origin-Resource-Policy: same-origin`, plus `nosniff`, `no-store` and
`Connection: close` as on every answer. The page is static: what the bridge is, that only
programs on this PC reach it, where to turn it off, the routes programs use and a link to
[telemetry-bridge](../../telemetry-bridge.md). No data, no port, no script or style.

The guard is unchanged and covers `/`: `Host` must be this server, a browser `Origin` must be
this server, `Sec-Fetch-Site` must be `same-origin` or `none` (a typed address sends `none`).
`Router::routes()` lists the routes, so a test checks the page names every one of them. `/` is
no longer in `NOT_SERVED`; `/favicon.ico`, `/missions` and `/stats` still answer `404`.

## Slots for the open pull requests

- **PR #120** (`feat/telemetry-port-choice`, merged in): the **Remember passphrase** row
  (`#tele-remember`) belongs to **Connection**: it sits first under the on switch, above Data and
  recording, with the index entry `{id: 'tele-remember', cat: 'telemetry', sec: 'Connection',
  anchor: 'tele-remember', fallback: 'telemetry'}`. Its render shot `settings-telemetry-remember`
  opens `[data-cat="telemetry"]`. Follow-up: move the "Fix the port" block up beside channel and
  port.
- **Display window** (`feat/display-windowed`, merged in): the Windowed / Borderless /
  Fullscreen row (`DisplayModeSetting`, `#tele-display-mode`) has its own rail child `display`
  -> `tele-display-mode` ("Display window", after Data and recording) and one index entry
  (search words windowed, borderless, fullscreen). Render shot `settings-display-mode-*` in
  `render-display.cjs` opens `[data-cat="telemetry"]`.
- **PR #115** (`feat/telemetry-lan-view`, merged in): `LanDevSection` (now `LanSection`, a
  titled card `#lan-view` since 1.13.0) left McpCard and sits near the end of
  `TelemetryCategory.svelte`, with the rail
  child `lan` -> `lan-view` and two index entries (`sec: 'LAN view'`). All three show only in a
  build with LAN view (`lan_status` available; `lib/stores/lan.svelte.ts`, read once), then
  never a shipped one (every shipped build has it since 2026-12-22), so they carry `lan: true`
  rather than `dev: true` (a shipped build would count them as hidden developer settings). The mock's `&lan=on` answers the available sample; render
  shot `settings-tree-lan`.
- The display's "turn it on" strings (now in `DisplayShell.svelte`, shared by the display window
  and LAN view's paired page) say "Settings > Live telemetry" (Missions: "Settings > Live
  telemetry > Data and recording").

## Checks

- Node: `tests/settings.test.ts` (categories, sections, index sections, `categoryOfSection`,
  `revealChain` (a search result lands on its own control, not a card with the same id), every
  id of the old flat section map, `stepTree`, `parseTreeState`, `telemetrySummary`, telemetry search hits,
  relay section, LAN view section, stream overlay section), `tests/telemetryalerts.test.ts`
  (`NOTIFICATION_MODES`), `tests/quicksettings.test.ts` (`lanStatusLine`, `overlayStatusLine`,
  the drawer's groups, stores and links).
- Rust: `starorg-bridge` (`Reply::html` headers, `/` behind the guard, `Router::routes`),
  `bridge::tests::root_page_is_static_and_lists_routes`.
- Renders: `app/scripts/render-screens.cjs` shots `settings-tree*` and `telemetry-quick*`, light
  and dark, 1280x800 and 1000x700.

## Since: the Cockpit group

The sidebar's Cockpit group ([cockpit-group](cockpit-group.md)) adds the pages Missions & stats, Sharing and Display window; its ownership table says which settings are shown where (the same components, no copies). Settings' "Open relay settings" now opens Cockpit > Sharing; the relay join dialog still opens the drawer on Live telemetry.
