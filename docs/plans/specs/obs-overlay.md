---
title: "Stream overlay: a local-only OBS view of Live telemetry"
tags: [docs, plans, specs]
status: active
updated: 2026-12-27
---

# Stream overlay: a local-only OBS view of Live telemetry

Owner request (2026-12-21): "lets also plan for a local pc only veiw for obs overlay". No tracking issue yet: open one and link it in `docs/plans/now/todo.md`. Branch to cut from `origin/dev`, for example `feat/telemetry-obs-overlay`, after the prerequisites below.

Read before building: [telemetry bridge](../../telemetry-bridge.md) (loopback transport and guard), [LAN view](telemetry-lan-view.md) (projections, canary, served-file closure, second Vite entry), [display window](telemetry-display-window.md), [alert sounds](alert-sounds.md), [telemetry relay](telemetry-relay.md).

## Prerequisites (separate commits, before stage 1)

1. **Multi-entry Vite build with a manifest.** On `dev`, `app/vite.config.ts` has one entry and no `build.manifest`. `app/remote.html` and `lan/assets.rs` exist only on `origin/feat/telemetry-lan-view`, and `lan/assets.rs` hard-codes `MANIFEST = "remote-manifest.json"` and `ENTRY = "remote.html"`.
   - **Preferred:** start stage 1 after LAN stage 3 merges, then turn `lan/assets.rs` into a shared module (`app/src-tauri/src/served_assets.rs`) that takes the manifest name and entry name. Both LAN and overlay call it.
   - **Fallback (if LAN slips):** one commit on `dev` that adds `build.manifest` and the `rollupOptions.input` map, plus the shared served-asset module. The LAN branch then rebases onto it.
2. **`background_wanted()`.** `telemetry_bridge_sync` (`app/src-tauri/src/contract/telemetry.rs`, about lines 1125-1160) computes `want = settings.enabled && prefs.enabled` for the bridge only; the LAN spec left LAN-only background streaming undone. Add one function `background_wanted(settings, bridge, lan, overlay) -> bool` in its own commit, used by every sync path, so the LAN branch and this branch merge cleanly.
3. **`starorg-bridge` crate changes** (own commit, own crate tests; see "Crate changes").

## Goal

The player adds one or more **OBS Browser Sources**. Each points at `http://127.0.0.1:<port>/o/<id>` on the same PC and shows a small, transparent, read-only overlay drawn from Live telemetry. Four widgets:

1. **Ship status bar**: speed, G, hull, shields, hydrogen fuel, quantum fuel, quantum time to arrival while travelling, and the ship class. Built on the same low marks and number formats as the glance bar, with G and hydrogen added (the glance bar has neither).
2. **Alert pop-ups**: the Live telemetry alerts, as short cards that fade out.
3. **Mission tracker**: the tracked contract, its current objective, objective progress, time left and rewards.
4. **Session stats**: time played, deaths, ships lost, missions done, earnings (earned and net), and kills once a source exists (open question 1). The wallet balance is never included.

The player picks a preset in the app, sets size, corner, theme and transparency there, and copies a ready OBS URL.

**Privacy defaults.** Location, names (own and others), shard, ship name and CrimeStat are **off** on every preset. Earnings deltas and mission rewards are **on**, because the owner asked for them and neither is the balance. Each of these has its own switch per overlay. The wallet balance, server addresses, ports and session ids are never served at all.

## Non-goals

- **No network exposure.** The overlay binds only `127.0.0.1`. No LAN mode, relay, cloud, or hosted overlay URL.
- **No game actions, ever.** The overlay server has no `POST` route and cannot reach `TelemetryHost::trigger`.
- **No writes to OBS** beyond one Browser Source. No `window.obsstudio`. Revised 2026-12-23 (owner): **Add to OBS** creates or updates the overlay's own Browser Source ("StarOrg Codex: <overlay name>", one per overlay, found again by its address) in the current scene over obs-websocket v5 on `127.0.0.1` only, on a button press; nothing else in OBS is changed, and of other Browser Sources only the address is read, to find one made by hand (2.1). Adding by hand stays fully supported (numbered steps on the card).
- **No wallet balance**, even with a switch (`bridge::MASKED`, and the display spec's "never stored or shown").
- **No server address, port or session ids.** The app never reads them.
- **No chat, follower or donation widgets**, no third-party stream integrations.
- **No change to the main window or the display window.**
- **No recording or replay control.** A replay playing in the app shows as a replay on the overlay, unmarked on stream (open question 4).

## User flow

### Entry points

- **Live telemetry page**: a labelled **Stream overlay** button (OBS icon plus text) next to "Open cockpit" and "Relay settings". Opens a drawer following `RelayDrawer.svelte`. While on: "Stream overlay: on, N connected". While any sensitive switch is on in any overlay, a one-line reminder: "Stream overlay shows: location" (the switched-on kinds).
- **Settings -> Advanced -> Experimental -> Stream overlay (OBS)**: the same content as a section after `BridgeSection.svelte`, inserted with one line in `AdvancedCategory.svelte`.

### Steps

1. Turn on **Stream overlay** (off by default). The badge reads: off / waiting for Live telemetry / listening on `127.0.0.1:<port>` / port in use / failed: <reason>.
2. Pick an overlay from the preset list. Each row has a live preview at the chosen size, on a checkerboard.
3. Adjust cosmetics (size, corner, theme, background opacity, scale), privacy switches, and the alert filter. Sound is off (and not offered in v1; see stage 5).
4. Press **Copy OBS URL** (the default button), which copies the short URL `http://127.0.0.1:<port>/o/<id>`. Cosmetics then follow the app live. **Copy URL with options** is the second button, for one source shown at different sizes in different scenes. **Copy size** copies `width x height` for OBS's Width/Height fields.
5. OBS steps, shown in the drawer as a numbered list with a "Show me" toggle for user-guide screenshots:
   1. In OBS: **+** -> **Browser**. Name it, for example "Codex ship bar".
   2. Leave **Local file** unticked and paste the URL into **URL**.
   3. Enter the Width and Height the app showed.
   4. Leave **Custom CSS** at OBS's default (it sets `background-color: rgba(0,0,0,0)`). Add nothing.
   5. Recommended: tick **Shutdown source when not visible** and **Refresh browser when scene becomes active**. If **Use custom frame rate** is ticked, set 30.
   6. Set **Page permissions** to **No access to OBS Studio** (the OBS default may differ; stage 0 confirms).
   7. Leave **Control audio via OBS** off.
6. **Sample data** (toggle, off by default): drives every connected overlay from `starorg-telemetry`'s synthetic stream (the bridge doc's "synthetic stream", messages starting `mock:`), not the mock backend, which the release app does not run. While sample data is on, real frames, alerts, missions and session values are **not** sent to overlays (no mixing). The app shows a persistent "Overlays are showing sample data" banner. It turns itself off after 5 minutes and at app start.
7. **Test alert** sends one sample card to overlays that show alerts. Display only; no sound.

Panel text, in plain words: "The overlay runs only on this PC (127.0.0.1). OBS draws it into your stream, so anything you switch on here is visible to everyone watching. The URL holds no password and no private settings, so showing it on stream is safe." And: "Alerts follow your Notifications setting: with Notifications Off, only Test alert shows."

## Where it is served (decision)

| Option | For | Against | Verdict |
|---|---|---|---|
| Add routes to the **telemetry bridge** server (8765) | Loopback, guarded, has a lifecycle | Same origin as `POST /api/trigger`: script in the overlay page (an XSS via game text) would be same-origin with the press route. Its routes serve a wider masked frame (shard, tracked contract with giver, ship name). Deck clients pin its JSON shape and port. Couples the overlay to the bridge switch | No |
| The **LAN view** crate `starorg-lan` | Static serving, CSP, projections | Refuses loopback binds outside tests (`bind_allowed`) by design. Pairing and signed requests make no sense for a same-PC OBS page; a key in CEF `localStorage` per source is fragile. LAN binding is the opposite of "local only" | No |
| **A new loopback listener on the `starorg-bridge` transport crate** | Binds `Ipv4Addr::LOCALHOST` only, drops non-loopback peers, checks `Host`/`Origin`/`Sec-Fetch-Site`, caps connections/streams/heads, exact-path `Router`, `Reply::new(..).header(..).body(..)` covers static bytes. Own port = separate origin from the press route. Own switch, port, lifecycle | One more port. Some lifecycle code (copied from `BridgeHost`). Needs small crate changes (below) | **Yes** |

Decision: a new app module `app/src-tauri/src/overlay.rs` (plus `overlay/project.rs`, `overlay/alert_text.rs`, `overlay/tests.rs`; static files through the shared `served_assets.rs`). It runs a second `starorg_bridge::BridgeServer` with its own `Router` and `Config`. No new crate, no new dependency. CLI and MCP crates still do not link it: `no_http.rs` `FORBIDDEN` and the `ci.yml` `cli-deps` regex already cover `starorg-bridge`.

### Crate changes (`starorg-bridge`, own commit, own tests)

The crate cannot serve the overlay's headers as it stands:

- `STREAM_HEAD` in `server.rs` is a fixed byte string with `Cache-Control: no-cache` and no CSP, `Referrer-Policy` or CORP.
- `busy()` (503, text "the bridge is busy; try again shortly"), `Reply::not_found()`, `Reply::forbidden()` (JSON) and the 405 are built inside the crate.
- `SseEvent` has `data`, `named` and `comment`; there is no `retry:` line.
- `Router` has `get`, `get_json`, `get_json_etag`, `post`, `post_json` and `sse`; `Handler::method()` is GET or POST, so `HEAD` gets 405.

Add:

1. `Config.default_headers: Vec<(&'static str, String)>`, applied to every reply, including `STREAM_HEAD` (built per server at start) and the internal 403/404/405/503 replies. Default empty, so the bridge's bytes do not change (pinned by an existing-bytes test).
2. `Config.stream_cache_control` (default `no-cache`; overlay sets `no-store`).
3. `Config.error_body: ErrorBody::{Default, EmptyHtml}`. With `EmptyHtml`, every crate-built error reply has `Content-Type: text/html; charset=utf-8` and the body `<!doctype html><title></title>` (transparent in CEF). This keeps "the bridge is busy" or `{"status":"FORBIDDEN"}` text off the stream if OBS's first load is refused.
4. `SseEvent::retry(ms)`.
5. A test seam for the peer check: `accept_loop` checks `peer.ip().is_loopback()` inline. Extract `fn peer_allowed(ip: IpAddr) -> bool` and unit-test it; no simulated socket.

`HEAD` is **not** added. The overlay is **GET only**; everything else gets 405.

`starorg_bridge::guard::check` is `pub(crate)`. The app does not call it; the `BridgeServer` applies the guard to every request with the bound port.

## Architecture

### Data source

The overlay reads the same `BridgeHub` the bridge reads on `dev` (`telemetry_hub.rs`: the latest raw frame as `Arc<Value>`, the `gamelog` state and alerts) plus a backend reference for missions and session views. It does not use the LAN branch's `deliver_event` / `LanTap`, so this branch does not touch that code. The frame in the hub is raw JSON; `overlay_frame` parses it with `starorg-telemetry` into a snapshot first and projects from the parsed form.

### Lifecycle (`OverlayHost { sync, shutdown, status }`, held by `TelemetryHost` next to `bridge`)

- **When it listens.** While `[overlay] enabled` **and** the Live telemetry feature switch are on. It does not need a running stream or game, so OBS pages stay connected and invisible.
- **Background stream.** While the overlay listens, a game channel is set up and at least one overlay page has its event stream (`/o/<id>/events`) open, the stream runs with the Live page closed, through `background_wanted()` (prerequisite 2). The switch alone holds no stream: listening with no page connected, nothing starts for the overlay, and the card's badge reads "Listening on 127.0.0.1:<port>, waiting for an OBS page" with a line saying the game stream starts when a Browser Source opens an overlay URL. The hold follows LAN view's device hold through one shared rule (`crate::stream_hold::StreamHold`, used by both): the first page's stream runs `telemetry_bridge_sync` at once (`OverlayHost::set_on_hold`, wired in `lib.rs` like LAN's), the last one leaving runs it after `RELEASE_GRACE` (10 s), and that release is dropped when a page came back meanwhile, so an OBS source that reconnects (a scene switch, a refresh) does not stop and restart the stream. The hold itself lasts through the grace (`StreamHold::held`: from the first page until the release actually ran), so any other sync inside it (the Live page closing, a settings save, LAN view letting go) keeps the stream too. `overlay_wants_background` asks `OverlayHost::wants_stream` (listening and held) under the sync gate, next to LAN's want. The channel is the one streaming now when it is an offered channel, whatever its `USER.cfg` line reads, else the offered channel carrying the telemetry line (`crate::telemetry::background_target`). A screen's stop works that out again before it hands the stream over (`TelemetryBackend::telemetry_background_refresh`, both backends), so closing the Live page keeps the channel the page streamed. A channel that was never set up is never started for the overlay alone: with none set up and nothing streaming, the card's badge reads "Listening on ..., no game channel" with the hint to set one up, or to open an overlay in OBS first and then the Live telemetry page (the page's stream goes on for the overlay only while a page is connected) (`OverlayStatus::no_channel`); pages stay `idle` (transparent). A typed passphrase stays with a kept stream (it is forgotten when the stream really stops).
- **When it stops.** Either switch off, and at app exit (`RunEvent::Exit` -> `telemetry_shutdown`).
- **Port.** Fixed, default **8768**, `[overlay] port`. `overlay_port_problem(port, live_port, bridge_port, lan_port)` refuses ports below 1024 and equal to the game's telemetry port, the bridge's port (8765) or the LAN port (default 8766), read at call time (`feat/telemetry-port-choice` changes how the live port is picked). `lan_port_problem` on the LAN branch gains the overlay port as a fourth argument, so LAN cannot take 8768. Port in use -> state `port_in_use`; never falls back, so the OBS URL stays the same across restarts. The UI warns that changing the port changes every OBS URL.
- **Activity lines.** "Stream overlay: listening (127.0.0.1:8768)", "stopped", "not started: <reason>". Nothing about clients.
- **Feature flag.** App crate feature `overlay = []` plus `OVERLAY_AVAILABLE`. Off in release builds until stage 6; since stage 6 (2026-12-22) in the crate's `default`, so in every shipped build, the switch off until the user turns it on.

### Routes (exact paths, GET only; everything else 404; other methods 405)

| Route | What |
|---|---|
| `GET /o/<id>` | `overlay.html`, the same bytes for every id. The page reads `<id>` from its path. One route per known id: the presets plus `custom-1` to `custom-4`. Query strings are split off before routing (`request.rs`), so `/o/<id>?w=..` matches |
| `GET /o/<id>/events` | `text/event-stream`, the overlay projection for that id |
| `GET /o/<id>/sound/<sound-id>` | Stage 5 only, and only if that overlay's sound is on. The library file by content id, existing id check and 2 MiB cap |
| Static files | Exactly the files in the overlay entry's manifest closure, plus fonts. No prefix routes, no path joining |
| `GET /o/<id>/probe` | `204`, empty. Only for the optional loader file |

No `POST`, no `OPTIONS` answer, no CORS header on any reply.

### Front end

- **Vite entry.** `app/overlay.html` -> `src/overlay.ts` -> `OverlayApp.svelte`, in `build.rollupOptions.input` (prerequisite 1). Static imports only, no lazy chunks, no mock backend, no Tauri IPC.
- **Transport.** A standalone reader `lib/overlay/stream.ts` over plain `EventSource`. It does **not** implement the `Transport` interface (`kind` is `'tauri' | 'mock'` on dev, plus `remote` on LAN), so `lib/contract/client.ts` and the contract wiring stay out of the bundle. A source test checks the overlay tree never imports `lib/contract/client.ts`. `Transport.onOverlay` exists for the app window only.
- **Reuse.**
  - `DisplayShell.svelte` is not mounted (tabs, standby, Start button and bar do not belong on stream).
  - Logic reused: `barWidth`, `fixed`, `pct`, `clockText` and the low thresholds from `lib/telemetry.ts`; `auec` and `objectivesText` from `lib/missions.ts`; `severityTone` and `severityLabel` from `lib/telemetryAlerts.ts`.
  - **Not reused as is:**
    - `glanceItems` (`lib/telemetry.ts:1428`): its title is `shipLabel(ship.name)` (the player-chosen ship name), it returns `place` and `crimeStat`, it reads `snap.vitals.health` without a null check, it needs `mode` and the seat view (fuel reads "unknown" off the pilot seat), and it has no G or hydrogen. The overlay gets its own `overlayBarItems(projection)` in `lib/overlay/items.ts` that reads only the projected fields, with the same thresholds and formats, and adds G and hydrogen.
    - `sessionItems` (`lib/session.ts:47`): takes `wallet`, returns Spent, Per hour, From contracts, Shards, Dropped and Blueprints with `blueprint_names`. The overlay gets `overlaySessionItems(projection)` with the pinned ids `played, deaths, ships_lost, kills, earned, net, missions_done`.
    - `BigGauge` uses `transition-[width] duration-100` (`BigGauge.svelte:51`), against the animation rule. Not used; the overlay draws its own static bars.
  - No icon helper exists in `telemetryAlerts.ts`; `OverlayAlerts` has a small severity-to-icon map of its own.
  - New components in `components/overlay/`: `OverlayBar`, `OverlayAlerts`, `OverlayMission`, `OverlaySession`; for the graphic style `OverlayShip`, `OverlayShieldDiagram`, `OverlayMeter`, `OverlaySpeed`, `OverlayQtRing`, `OverlaySystems` (flat in the same folder), with the pure helpers in `lib/overlay/graphic.ts` and the maker table in `lib/makerTheme.ts` (a verbatim copy of the LAN branch's file). A test asserts the overlay entry imports no store from `lib/stores/` other than `lib/overlay/state.svelte.ts`.
- **Root CSS.** `html, body { background: transparent !important; margin: 0; overflow: hidden }`. The app's global body background and theme classes are not applied. Theme comes from the overlay's `theme` option, never `prefers-color-scheme`.

### Projections (allowlist, built in Rust; the page gets nothing else)

`overlay/project.rs` builds new JSON per overlay from named fields only ("built by allowlist, not by removal", as LAN). A field added to a type later is not served until named here. Canary tests check the **served JSON**, not only what is drawn.

- **`overlay_frame(snapshot, privacy, gamedata)`**:
  - always: `speed`, `g`, `hull`, `shield` (as `ship.shield`, the same value the glance bar reads), `hydrogen`, `quantum_fuel`, `qt_state`, `qt_eta_s`, `mode` (ship / on foot / away), `seat_pilot` (bool, so fuel shows "unknown" off the pilot seat like the glance bar), and `class` (the ship class display name from loaded game data; absent if game data is not loaded).
  - on foot: `health`, `oxygen` (always present, `null` when unknown).
  - switch-gated: `ship_name` (`vehicle.state.name`) under **Ship name**; `place` (innermost place name) and `qt_destination` under **Location**; `crime_stat` under **CrimeStat**. Absent keys, not `null`, when off.
  - graphic style (always, numbers and fixed words only): `shield_faces` (each face's level 0..1, 2 places, at most 8 faces, `[]` when the game sends none), `shield_off` (bool, the shield emitters are in the power-off list), `qt_spool` (0..1, rounded), `systems` (an object of at most six fixed lamp words, `nominal`/`minor`/`major`/`off`, for the keys `pwr`, `wpn`, `thr`, `shld`, `cool`, `qdrv` only; never `radr`, `prox`, `hit`, `misl` or any other lamp).
  - `maker`: a fixed maker id (`aegis`, `anvil`, `drake`, ...) or `null`, derived in Rust from the ship class prefix (`project::maker_of_class`, the same table as the LAN view and the shared fixture `app/tests/fixtures/maker-classes.json`). Served **only** when this overlay's **saved** accent is Ship maker (`[cosmetics] accent = "maker"`); a URL `accent=maker` never adds it. It can say more than what is on screen (an element preset shows no class; without game data `class` is null but the maker still comes from the raw class prefix), so it is served only because the streamer chose it; the card warns ("viewers can tell who built your ship") and the overlay's "shows" list names ship maker colours. The raw class id is never served (test walks all 256 switch states with the maker on).
  - **Element presets** (`shields`, `hull-fuel`, `speed` without the whole bar): the bar minus its title keys (`project::TITLE_KEYS`: `class`, `ship_name`, `place`, `qt_destination`, `crime_stat`), since no element draws a title or extras (`project::elements_only`; test `element_presets_get_the_bar_and_nothing_else` with every title switch on).
  - never: `frame.raw` (not even masked), `player_name`, `uec_balance`, `tracked_contract`, `seat_name`, entity ids, `game.debug.*`, header times.
- **`overlay_alert(alert, privacy)`**: `{seq, rule, severity, title, text, ttl_ms}`.
  - `HubAlert` (`telemetry_hub.rs:86`) has `rule`, `severity` (`'info' | 'warn' | 'critical'`), free `text`, `value: Option<f64>`, `test`, `supersedes`; no title.
  - `title` comes from the rule's fixed label in `crates/starorg-telemetry/data/alerts.default.json`, never from `text`.
  - `text` comes from the fixed **overlay text table** (`overlay/alert_text.rs`) keyed by rule id, with only `{value}` (the single `value`) filled in. Rules without an entry show the title only.
  - Game.log event alerts are allowlisted by kind; kinds that name people (People and handle lines) are never served.
  - **Notifications gate.** The overlay follows the bridge's gate (`bridge.rs` `alerts()`, around line 590): with Notifications Off, no real alerts are sent. Test alert still works.
- **`overlay_mission(view, privacy, places, givers)`** from `telemetry_missions`' `tracked_contract` and the matching active mission:
  - `title`, `objective`, `done`, `total`, `ends_at_ms`, `reward_auec` (when game data gives one) and `blueprint_count` (under **Mission rewards**). Never blueprint names, never the giver.
  - **Player contracts.** When the giver is not a game-data mission giver, `title` becomes "Player contract" and no `objective` is served unless **Other players' names** is on (the player wrote both; either can hold a handle). With no game data loaded, every giver counts as a player.
  - **Places in mission text, fail closed.** With **Location** off, every place name from the loaded `starmap` list in `title` or `objective` becomes "a location". If no place list is loaded, `title` becomes "Contract" and `objective` is left out. Best effort even with game data (misspellings, names not in the data); stated in the privacy doc.
- **`overlay_session(view, privacy)`**: `played_s`, `deaths`, `ships_lost`, `missions_done`, `missions_accepted`, `kills` (once a source exists); `earned`, `net`, `partial` under **Earnings**; `shard`, `shard_count` under **Shard**; `handle` (`player_name`) under **Own handle**, session header only.
- **Not read by any projection:** settings, paths, Activity, recordings, the passphrase, the endpoint, launcher variables, alert settings. People is read in one place only: the kills count (open question 1), which reads the death lines in `crates/starorg-telemetry/src/gamelog/people.rs`, matches the player's handle in memory, and serves only the number. A canary checks the handle and victim names never appear.

### Events (SSE on `GET /o/<id>/events`)

- On open: `retry: 2000` (`SseEvent::retry`), then `event: hello` `{v: 1, build, overlay: {id, widgets[], cosmetics}}`. `build` = app version plus asset manifest hash.
- `event: state` `{link: "streaming" | "idle" | "replay" | "sample"}`. `idle` covers no game, stream stopped, overlay off, no channel. The page draws nothing on `idle`.
- `event: bar`: coalesced latest-wins, **at most 4 a second**, only when a shown value changes after rounding to displayed precision.
- `event: alert`: every alert that passes the overlay's alert filter and the Notifications gate. Not coalesced.
- `event: mission`, `event: session`: on change only, checked at most once every 2 s (the host diffs the polled missions fold).
- `event: config`: when the user changes this overlay's cosmetics, widgets, privacy or alert filter. Applied live.
- Heartbeat: `overlay.rs` sends an SSE comment every 15 s (`stream_loop` sends none itself).

### Reconnect and "invisible while waiting"

- **The page owns reconnection.** Chromium's `EventSource` retries after network errors (connection refused while the app is closed), but closes for good after a non-200 reply or a wrong `Content-Type` (over-cap 503, 404 for a removed custom id, 403). The page runs its own loop: when `readyState === CLOSED`, or after 35 s with no heartbeat or event, it closes the source and opens a new `EventSource` after 2 s, backing off to 10 s.
- **While disconnected**, every widget hides after a 5 s grace (`stale=hide`, default) or dims to 40 % (`stale=dim`). Never a "disconnected" text or spinner.
- **Build reload.** When `hello.build` differs from the build baked into the page, the page reloads once. Guard: a `sessionStorage` key `overlay-reloaded-for=<build>`; if it already names this build, no reload. Disabled under `vite dev` and when `import.meta.env.DEV` is set. HTML is `no-store`; assets are content-hashed and `immutable`.
- **OBS loads the source before the app is up.** The first navigation is refused (connection refused). What CEF draws then is **not verified** (stage 0).
  - If transparent: "Refresh browser when scene becomes active" is enough.
  - If visible: ship a **loader file**. Settings writes `overlay-<id>.html` into the app's data folder and the source uses **Local file**. OBS serves local files under `http://absolute/...`, so the loader's requests carry `Origin: http://absolute` and `Sec-Fetch-Site: cross-site`. The loader sends `fetch('http://127.0.0.1:<port>/o/<id>/probe', {mode: 'no-cors'})` every 2 s; the guard answers `403` (with the empty HTML body), and any answer means the server is up. It then calls `location.replace('http://127.0.0.1:<port>/o/<id>')`. No CORS needed. Stage 0 confirms a `no-cors` fetch from that scheme reaches loopback.
  - Residual: OBS "Refresh cache of current page" while the app is down reloads the `http` URL; stage 0 shows how that looks.

### Sound (stage 5, built 2026-12-23 as below; the original plan follows for the record)

Built on owner request: per overlay **Play alert sounds in the overlay**, off on every preset, offered with the alerts widget. The sound rides on alert cards the overlay already shows (privacy and filters apply), as ids only (`{tone, voice, fallback_tone, spoken}`); no sound route, no own files (their fallback tone plays), no per-overlay volume or critical-only (OBS's mixer sets the level), no speech on the page (voice line or stand-in tone). The card says the app window plays too and how to mute it. Truth: [telemetry-overlay](../../telemetry-overlay.md#alert-sounds).

- The app already plays alert sounds and OBS usually captures desktop audio, so overlay sound would double them. Off on every preset; v1 ships without it (open question 9).
- If built: per overlay "Play alert sounds in this overlay", own volume and critical-only. The page uses `lib/alertSound.ts` (`playSteps`, the limiter, one at a time, critical cuts in) with the PC's per-alert plan and `setFileLoader` pointing at `/o/<id>/sound/<sound-id>`. Needs the alert-sounds spec's remote-stage change (resolve the plan whenever notifications are not Off, add `pc_sound`).
- **No speech on stream.** The PC's plan can be `speech` or `tone_speech`, and spoken text is the alert's free text (place, handle, shard). The projection turns every speech step into its tone step before sending; nothing speakable is ever sent. A test pins this.
- The drawer offers two setups only: "Sound on here **and** Control audio via OBS on, with the app's own sounds muted or desktop audio excluded", or "Sound off here and let OBS capture the app".
- Stage 0 checks autoplay without a gesture. If it fails, the option is removed.

## Privacy model

1. **Safe defaults.** Location, Ship name, CrimeStat, Own handle, Other players' names and Shard are off on every preset. Earnings and Mission rewards are on (deltas and contract rewards, never the balance).
2. **Per overlay.** A "chatting" scene can hide what a "flying" scene shows.
3. **Server-side only.** Switches live in `config.toml` and are applied in the Rust projection. The page never receives data it will not show. No privacy flag can be set from the URL.
4. **Visible state.** Each overlay row lists in words what it puts on stream ("Shows: speed, G, hull, shields, fuel, earnings"). Switched-on sensitive kinds are in a warning tone.

| Switch (per overlay) | Default | Adds | Widgets |
|---|---|---|---|
| Earnings | **on** | Session earned and net (deltas) | Session |
| Mission rewards | **on** | Reward aUEC and blueprint reward count | Mission |
| Location | off | Place name, quantum destination, place names inside mission text | Bar, Mission |
| Ship name | off | The ship's own (possibly player-chosen) name; the class is always shown | Bar |
| CrimeStat | off | The CrimeStat number | Bar |
| Own handle | off | Your handle | Session header |
| Other players' names | off | Titles and objectives of player-made contracts | Mission |
| Shard | off | Shard name and shard count | Session |
| Wallet balance | not offered | Never served | none |
| Server address, ports, session ids | not offered | Never read | none |

Alert filter per overlay: minimum severity (default **`warn`**) and categories (ship, combat, mission, session). Session-category alerts are off by default (dull on stream; some name places).

## Security

`BridgeServer` guard (applied by the crate to every request with the bound port):

- `Host` must be `127.0.0.1:<port>` or `localhost:<port>`.
- `Origin`, when sent, must be `http://` plus one of those.
- `Sec-Fetch-Site` must be `same-origin` or `none`.
- Repeated `Host`, `Origin`, `Sec-Fetch-Site` or `Content-Length` -> `400`.
- Binds `127.0.0.1`, drops non-loopback peers.
- The copied URL always uses `127.0.0.1`, never `localhost` (CEF may try `::1` first; the server is IPv4 only).

Every reply, including SSE and crate-built errors, carries (via `Config.default_headers`):
`Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self'; connect-src 'self'; media-src 'self' blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy: same-origin`. HTML and SSE carry `Cache-Control: no-store`.

Caps (this instance's `Config`):
- 16 connections, 8 streams in all (`max_streams`).
- At most 4 streams per overlay id, done in app code: the `sse` open closure counts per id and returns `Err(reply)` (empty HTML 503) when full; the count drops when `SseSender::is_closed()` turns true.
- The 8-stream budget is tight: `full` plus four presets across scenes with "Shutdown source when not visible" off reaches it. The drawer shows "N of 8 overlay pages open" and the guide recommends the shutdown option.
- 8 KiB heads, 10 s read/write timeouts, 64 queued events per stream, latest-wins for `bar`.

### Do we need a token? No

- **Who can connect.** Only programs on this PC. Viewers cannot reach the streamer's `127.0.0.1`. A local program running as the user could read a token from `config.toml` or the keyring anyway, and can already read the bridge (when on), `Game.log` and app memory. A token adds no protection against the only party that can connect.
- **Web pages in the streamer's browser** are stopped by the Host/Origin/Sec-Fetch-Site guard and the lack of CORS, not by a token. DNS rebinding is stopped by the `Host` check.
- **Cost.** The URL is exactly what streamers show (OBS source properties, screenshots, tutorials). A token would be a secret leaked by design, and each leak would mean rotating and re-pasting into every source.
- **Decision.** No token. The URL carries the overlay id (a public word such as `ship-bar`) and, only with "Copy URL with options", cosmetic options. Pinned by a test: builder output matches the grammar and contains no secret-shaped value and no privacy key.

### Threat table

| Attacker | Wants | Answer |
|---|---|---|
| Stream viewer | Private data from the picture | Only widgets and switches turned on are drawn; projections serve nothing else. Location, names, shard, ship name, CrimeStat off by default; balance never served. Alert text from a fixed table; no speech |
| Stream viewer who sees the URL | Reach it or learn settings | Loopback only. No secret, no privacy setting in the URL; the default copied URL has no options |
| Stream sniper | Where the streamer is | Location off by default (place, QT destination, place names in mission text, fail closed without game data). Shard off |
| Web page in a browser on this PC | Read the stream, CSRF | Guard: foreign `Origin` or `Sec-Fetch-Site: cross-site` -> 403. No CORS. No state-changing route |
| DNS rebinding | Read through its own name | `Host` must be `127.0.0.1:<port>` or `localhost:<port>` |
| Script via game text (contract title, objective) | Run code, press keys | Svelte text interpolation only; no `{@html}` in the overlay tree (source test). CSP `script-src 'self'`. No press route on this origin; the bridge's `POST /api/trigger` is another origin and its guard refuses it |
| Local program | Read telemetry | Possible, as with the bridge, with less data. Stated in privacy.md |
| Other computer on the LAN | Reach it | `127.0.0.1` bind and loopback peer check; no firewall prompt |
| Local client opening many streams | CPU or memory | Global and per-id caps; over-cap -> empty-HTML 503 |
| OBS scene with raised page permissions | OBS control APIs | Never calls `window.obsstudio` (source test). Guide says set "No access to OBS Studio" |

## UI per widget

All widgets: tabular numbers and fixed-width value slots (no layout shift); no hover, focus rings or pointer handlers; minimum 14 CSS px text at scale 100; legible over footage (1 px dark outline/shadow when `bg=0`, a backing plate at `bg` opacity otherwise); themes `hud` (default: light text, accent bars, no plate), `dark`, `light`.

- **Ship status bar** (`OverlayBar`): ship class (or ship name with the switch), then label/value pairs with thin static bars: Speed (m/s), G, Hull %, Shields %, H2 %, QT fuel %, and QT time to arrival only while travelling. Off the pilot seat, fuel reads "unknown" as in the glance bar. Below the low mark: the value and "LOW" as a solid dark-red pill (red text alone fails 4.5:1 on a plate over bright footage), no blinking. On foot or away: hidden (`foot=hide`, default) or Health and Oxygen (`foot=show`). Horizontal for wide sizes, 2-column grid for tall, by aspect ratio; the grid's columns take their items' width when they fit, so a LOW value stays on its label's line. Dim text (labels, content in places) holds 4.5:1 on a 70% plate over a bright or a dark frame (render check `contrast-text-*`).
- **Alert pop-ups** (`OverlayAlerts`): at most 3 cards from the anchored corner, newest nearest. Severity icon and colour, title, one line of text. 6 s (critical 10 s). A card enters with a 200 ms slide and fade towards its corner and leaves with a 180 ms fade drifting back, held at the place it had (noted before the cards change, out of the flow); the first card in and the last card out move too (global transitions; the stack's box comes with the first card and goes once the last has faded), and no card slides in during the first second after the first drawing. The cards that stay move to their new places by the `translate` property, so a card pushed while it is still sliding in keeps both movements instead of snapping. The fit check waits until a leaving card has gone. A critical card's badge gets a red ring (an outline, so it adds no overflow) that swells 3 slow beats (opacity) and goes; the badge itself stays at full strength. All instant with `anim=off` or reduced motion (`lib/overlay/motion.ts`). Same rule within 10 s collapses to one card with "x2".
- **Mission tracker** (`OverlayMission`): title (or "Player contract" / "Contract"), objective (2 lines, then ellipsis), progress "2 / 5", time left mm:ss (text updated once a second), rewards "12,500 aUEC · 1 blueprint". No tracked contract: hidden (`empty=hide`, default) or "No tracked contract".
- **Session stats** (`OverlaySession`): Played, Deaths, Ships lost, Kills (only when available), Earned, Net (signed; a gain in the good tone, a loss as a dark-red pill in the text look), Missions done. No wallet line. Missing values read "unknown", never 0 (as `SessionPanel`).
- **Sample mode**: no marker on the overlay itself; the app shows the banner.

## Graphic style

Owner ask (2026-12-21): "for obe do we expose each as individual elements or jsut 1 page? can we make it look cooler like bars and graphics for shields and stuff?" Answer: each preset is its own URL and its own OBS Browser Source (one page per element); `full` is the one-page option. This round adds a drawn look and three more single-element presets.

- **Per overlay `style`**: `graphic` (default for every preset and new custom slot) or `text` (the look above, kept unchanged). Saved in `[cosmetics]`, picked in the card's **Look** row, and overridable with `style=` in the URL.
- **Pure SVG and CSS.** No canvas, no images, no chart library. SVG arcs use `pathLength="100"` and `stroke-dasharray`, so a value change edits one attribute.
- **Widgets.**
  - *Shield diagram*: one arc per face, F1..Fn clockwise from the top with gaps (one face: a full ring labelled ALL; no faces sent: the total as one ring), coloured by state (ok / warn under half / danger below the low mark / grey when off). Each face fills **from its middle outwards** (`dashMid`), so a weak face is a short stroke on its own side of the ship, and a face under its low mark also tints its whole track red, so a dropped face is seen at a glance; a one-ring bubble fills clockwise from the top. A face that drops by 3 points or more flashes once (opacity). The total % sits in the middle under a ship outline; the `shields` preset adds the F labels (no SHIELDS caption: it ran into the bottom arc, and the preset says it). The ship outline is drawn nose up with F1 on top: F1 is not confirmed as the front for every ship (open check with real data), and the card says so for the shields and ship overlays.
  - *Hull*: a segmented bar (20 segments by a mask, fill by `transform: scaleX`), with damage ticks at 25/50/75 % under the bar, and a red notch through the bar's lower edge at the low mark only while the hull is within 20 points of it (on a healthy hull a red mark inside the fill read as damage there). The notch stays inside the gauge's own box, so a hull or health near its low mark never counts as overflow (it lowered the page's scale to 0.6 on foot). *H2* and *QT fuel*: segmented tanks (10 segments). Off the pilot seat they read "unknown" as in the text look.
  - *LOW*: a solid pill with its own dark-red fill (text is never coloured by tone over footage); the gauge's fill pulses 4 times on opacity (down to 45 %), then stays; the pill itself never fades, so LOW is always readable. No pulse with `anim=off` or `prefers-reduced-motion`.
  - *Speed*: a big number and an arc. The data has no maximum speed, so the arc is **relative**: full at the highest speed the page has seen for this ship, at least 300 m/s, rounded up to 100 (reset when the class changes or the player boards, `newShip`). The full-scale value is printed at the arc's end (`300`), so the arc never claims "near top speed" on its own. The small dial in the ship bar has no room for that number, so it draws the track only, no fill, with the number and `m/s`. A small vertical G meter beside it, full at 9 G, warn tone from 6 G.
  - *Quantum ring*: `qt_spool` while spooling/aligning, full while travelling with the ETA beside it; hidden when idle or off.
  - *System chips*: one icon chip per served lamp (power: bolt, weapons: crosshair, thrusters: flame, shields: shield, coolers: snowflake, quantum drive: arrow with speed lines), framed in the lamp's tone; an `off` lamp has a dashed border at 85 % opacity.
  - *Ship card*: framed card with corner brackets: title and speed on top, shield diagram left, hull/H2/QT fuel right, chips and QT text below. *Ship bar*: the same pieces in one horizontal strip.
  - *Alerts*: framed cards with a filled severity badge, sliding 24 px in towards their corner (transform and opacity, 200 ms) and leaving with opacity; at most 3.
  - *Mission*: framed, with a segmented progress bar (one segment per objective step, at most 12). No countdown bar: the projection has no start time.
  - *Session*: tiles (value over label, a top rule coloured by tone). No sparklines: the session projection has no series.
- **Element presets** (each with its own URL, size and corner): `shields`, `hull-fuel`, `speed` (table below). They get the bar projection only and draw nothing on foot.
- **`accent`**: `default` (the overlay's own accent) or `maker` (the frame, line and glass take the ship maker's colours and border shape: rail, brackets, dotted brackets, round, rounded, hex top, slant, notched). The maker colour is for the **frame only**: fills, arcs, chips and tiles keep the overlay's own state palette, so a red (Esperia), yellow (MISC) or orange (Drake) maker never makes a healthy gauge look like a warning. Shapes whose lines or cut corners reach into the box add inner room (`--mt`/`--mx` on top of the widget's padding: Gatac's top bar and points, Mirai's slants, round and square brackets, RSI's notches, Drake's corner dots: 5 px on every side, the sides only on the strip) and widen the widget by the same. Maker colours and border shapes from **AdobeWan AVS** (the LAN branch's `makerTheme.ts`, copied verbatim, and its `maker-borders.css`, adapted into `overlay.css` since the overlay keeps its own CSS). Only takes effect when the saved accent is maker (the maker id is a served field; see Projections). The page keeps the last maker through a short "no ship" (the shared `keepMaker` rule), and uses darker lines on the light theme.
- **`anim`**: `on` (default) or `off`. Off removes the LOW pulse, hit flash, critical pulse, alert slide and stack move, part fades, value easing and the root's stale fade; `prefers-reduced-motion: reduce` does the same.
- **Readable on any footage.** Text keeps the 1 px dark outline/shadow; at least 14 px at scale 100; plates default to 65 % opacity in the graphic style (light theme 78 %, so its grey labels hold on dark footage; `bg` sets it), with a 1 px dark keyline around the plate so the frame keeps its shape on bright footage; the light theme uses dark text. Objective, rewards and alert lines are content and use the text colour, not the labels' dimmer one. The render script checks text contrast against a bright (`#f4f6f8`) and a dark (`#05070a`) frame, from computed colours composited through the plates and every element's opacity: at least 4.5:1 for values, titles and content, 3:1 for labels and face letters. Lowest measured: 3.96:1 (dark theme labels on the bright frame), values and content above 4.5:1; the LOW pulse frozen at its dimmest is checked too (`pulse-*`). The text style is not contrast-checked (its default is outline text with no plate; `bg` adds one).
- **Motion.** Only `transform`, `translate`, `opacity` and the quantum ring's `stroke-dasharray` animate; every animation has a finite run count (test). Live values (meter and bar fills, G, the quantum ring, objective cells) ease to a new reading in `--ov-move` (180 ms), restarting from where they are, never queued; shield faces and the speed arc step to a new reading (a dash transition runs on the main thread: on them, with values at 4 Hz, it about doubled the page's work, measured 2026-12-27 in headless Chromium: 120-135 ms of main-thread work per 10 s without, 285-300 ms with, for `ship-card` and `full`); numbers change at once in tabular figures. A part that comes or goes while the overlay runs (the quantum ring, a LOW tag, a contract tracked, boarding or leaving the ship) fades in, with a small slide, 160 ms; nothing moves during the first second after the first drawing (`data-settled`), so a source opening has no entrance. The fit check waits for running transform animations (and a transition's empty placeholder) to end before it measures.
- **Page cost at 4 Hz.** The fit-to-box measure runs only when the widgets' shape changes: the page's effect reads one derived string (`fit.ts` `overlayShapeKey`: cosmetics, drawn parts, LOW tags, face and lamp counts, speed digits), not the `bar` object (a new object per event); a test pins that ten value-only bars keep one key. A value update edits text nodes, one `stroke-dasharray` per arc and one transform per meter.
- **Margins.** `full` keeps about 24 px between its widgets and the canvas edge (the usual safe area), as the per-preset scenes do.
- **Merge note.** `maker_of_class` exists in both `overlay/project.rs` and the LAN branch's `lan/project.rs` (same table, same fixture); fold into one when both land.

## Presets

| Id | Name | Widgets | Default size | Corner | Notes |
|---|---|---|---|---|---|
| `ship-bar` | Ship status bar | bar | 1280x64 | bottom | Horizontal strip in the graphic style |
| `ship-card` | Ship card | bar (grid) | 320x200 | bl | Compact; framed card in the graphic style |
| `shields` | Shields | shields | 220x220 | bl | Shield diagram with face labels and total |
| `hull-fuel` | Hull and fuel | hull_fuel | 360x140 | bl | Hull bar, H2 and QT fuel tanks |
| `speed` | Speed | speed | 280x210 | br | Speed dial, G meter, quantum ring |
| `alerts` | Alert pop-ups | alerts | 480x240 | tr | Min severity `warn` |
| `mission` | Mission tracker | mission | 440x160 | tl | |
| `session` | Session stats | session | 360x180 | br | Earnings on |
| `full` | Everything | bar, alerts, mission, session | 1920x1080 | n/a | Each widget in its own corner; one source for simple setups |
| `custom-1`..`custom-4` | Custom | any | copied preset | any | "Duplicate as custom" on a preset row |

Every preset defaults to `style = graphic`, `accent = default`, `anim = on`.

## URL option grammar

```
http://127.0.0.1:<port>/o/<id>[?<opt>(&<opt>)*]
id     = ship-bar | ship-card | shields | hull-fuel | speed | alerts | mission | session | full
       | custom-1 | custom-2 | custom-3 | custom-4
opt    = v=1                              ; grammar version; unknown versions -> defaults
       | w=<120..3840> | h=<40..2160>     ; layout box in CSS px (should match the OBS source size)
       | corner=tl|tr|bl|br|top|bottom|left|right|center
       | theme=hud|dark|light
       | bg=<0..100>                      ; plate opacity %, 0 = no plate (text outline only)
       | scale=<50..300>                  ; % text and spacing scale
       | stale=hide|dim
       | foot=hide|show                   ; ship-bar, ship-card, full only
       | empty=hide|show                  ; mission, full only
       | style=graphic|text               ; drawn look or the plain text look
       | accent=default|maker             ; ship widgets; maker takes effect only when saved as maker
       | anim=on|off                      ; off: no pulse, flash or slide
```

- **Cosmetic only.** No privacy flag, sound, widget list, port, host or token from the URL. Unknown keys ignored. Invalid value -> that key's saved value. URL over 512 characters -> no options.
- **Precedence.** A URL value overrides the saved cosmetics for that source; missing keys follow the app live via `event: config`.
- **Copy buttons.** **Copy OBS URL** (default) = short URL. **Copy URL with options** = every cosmetic key written out (`accent` only on overlays with a ship widget).
- **`accent=maker` is not a privacy switch.** The maker id is served only from the saved setting; on an overlay saved as `default`, the URL value changes nothing on screen.
- Parser `lib/overlay/options.ts`, mirrored by the Rust URL builder; both run `fixtures/overlay-url-options.json`.

## Performance budget (OBS keeps it running for hours)

- **Server.** `bar` at most 4/s and only on displayed-value change; mission/session on change; heartbeat every 15 s; idle = heartbeats only.
- **Page.** No `requestAnimationFrame` loop, no `setInterval` faster than 1 s (mission countdown only, only while shown), no infinite CSS animation, no `filter`/`backdrop-filter`/blur/animated shadows, no width/height transitions. Transitions only on `opacity`, `transform`/`translate` and the quantum ring's dash, 150 to 200 ms. Updates touch text nodes, one SVG `stroke-dasharray` per arc and one `transform: scaleX` per meter. Finite animations only: the LOW pulse runs 4 times, the critical badge's ring 3 times, the hit flash once.
- **Size.** Overlay closure at most 120 KB JS+CSS gzip-equivalent, fonts excluded. A test reads the manifest and fails over budget.
- **Targets** (stage 6, mid-range Windows PC, OBS 31, 1080p60 canvas, `full` at 4 Hz): browser source process CPU under 2 % of one core on average; under 80 MB per source; no growth over 2 hours (alert DOM bounded at 3 cards, event objects dropped once rendered).
- **Guide advice.** "Shutdown source when not visible", custom frame rate 30 when offered.

## Tests

- **Crate (`starorg-bridge`).** `default_headers` appear on normal replies, `STREAM_HEAD` and crate-built 403/404/405/503; an empty `default_headers` keeps the bridge's bytes unchanged; `stream_cache_control`; `ErrorBody::EmptyHtml`; `SseEvent::retry` wire format; `peer_allowed` (loopback v4/v6 yes, LAN/public no).
- **Canary (`overlay/tests.rs`).**
  - Fixture frame, missions view, session view, alerts, settings and People data carry canaries: a handle, a balance (`987654321`), a shard name, a place name from a fake starmap, a giver, a player-made contract title, a ship custom name, a passphrase, a `USER.cfg` path, an entity-id-suffixed seat name, a CrimeStat value, a victim name, and alert free text.
  - For every preset and for "every switch off", every served byte (HTML, every asset, `hello`, `config`, `bar`, `alert`, `mission`, `session`) contains no canary.
  - Per switch, turning it on makes **only** that switch's canaries appear.
  - Balance, passphrase, victim name and alert free text never appear under any combination (exhaustive walk over all 2^8 switch combinations).
  - `bar` has no `place`, `qt_destination` or `crime_stat` key when their switches are off.
  - **No game data loaded:** with Location off, the mission title is "Contract", no objective is served, and no place canary appears; every giver counts as a player.
- **Allowlist shape.** Each projection's keys equal a pinned list per switch state.
- **No actions.** Router walk: every route is GET; `POST`/`PUT`/`DELETE`/`OPTIONS`/`HEAD` -> 405 or 404. Source test: `.trigger(` and `telemetry_trigger` absent from `overlay.rs` and `overlay/*`; the overlay front-end tree imports no command or `lib/contract/client.ts`.
- **Host/Origin/fetch metadata.** Refused: `Host: evil.example:8768`, `Host: 127.0.0.1:1`, `Origin: http://evil.example`, `Origin: null`, `Origin: http://absolute` on the page and events, `Sec-Fetch-Site: cross-site` on the page, events and a sound, duplicate `Host`. Accepted: same-origin without `Origin`, `Sec-Fetch-Site: none`, `localhost:<port>`. A `no-cors` probe with `Origin: http://absolute` gets a 403 with the empty HTML body and no CORS header.
- **Bind.** Local address `127.0.0.1`. Port problems refused: below 1024, game port, bridge port, LAN port. Port in use -> `port_in_use`, no other port tried. LAN's `lan_port_problem` refuses the overlay port.
- **Headers.** CSP and the three others on every reply including SSE and errors; HTML and SSE `no-store`; hashed assets `immutable`.
- **Served-file closure.** Only files in the overlay entry's manifest closure answer (shared chunks with `remote` included, since they belong to both); every other file in `dist/` gets 404; paths with `..`, `%2e` or `//` never match.
- **Transparency render (`app/scripts/render-overlay.cjs`, copy of `render-display.cjs`, `playwright-core`).** Headless Chromium against `vite preview` and a mock SSE server, `omitBackground: true`. Every preset at its default size, scales 50/100/200, every theme. Checks: alpha 0 outside widget boxes; `idle`, disconnected and `empty=hide` states fully transparent; the crate's empty-HTML 403, 404 and 503 pages fully transparent; no text under 14 CSS px at scale 100; no overflow (a widget outside the page's box, or a part of a widget spilling out of its own box, measured per element as `lib/overlay/fit.ts` does; the document's scroll size says nothing since the page clips); at scale 100 the page never lowers its scale; no element with `filter`, `backdrop-filter`, an infinite animation, or a `width`/`height` transition. PNGs to `.tmp/renders/overlay/`, never committed. Synthetic values agree with each other (the shield total is the faces' mean; the alerts match the gauges), as the app's Sample data does (`project::sample_frame`). Shots are taken at rest (`anim=off`, or after the LOW pulse's four beats), plus `pulse-*` frames frozen at the pulse's dimmest. Also rendered: `alone-<preset>-graphic-hud-s200-2x` (a real 200 %: the source sized twice as large; at its default size the page lowers a 200 % scale to fit), the states that change the graphics (`state-<state>-<preset>`: 1, 2, 6 and 8 faces, no faces, shields off, not on the pilot seat, on foot with `foot=show`, quantum idle/spooling/aligning, no lamps, high G, anim=off), and each maker's frame on the ship card and the shields element.
- **Reconnect (Playwright against the real `OverlayHost`, port 0).** Stop server -> widgets hide within 5 s; restart on the same port -> back without reload. Over-cap 503 and an unknown-id 404 close the `EventSource`; the page's own loop reconnects once capacity frees or the id returns. Heartbeat timeout -> reconnect. A different `hello.build` -> exactly one reload; a second `hello` with the same new build -> no reload.
- **Rate.** 100 frames in 1 s -> at most 4 `bar` events; unchanged displayed values -> none; alerts never dropped under that load. Several alerts in one tick all arrive, oldest first (the page puts each in front, so the newest ends nearest the corner). Mission and session go out only on change (sample data over more than one slow read: one of each). Test alerts pressed with no page open are not kept for a later page.
- **Sample mode.** With sample on and a real stream running, no real frame, alert, mission or session value reaches an overlay; auto-off after 5 minutes; off at start.
- **Notifications gate.** Notifications Off -> no real alert events; test alert still delivered.
- **URL options.** Shared fixture in TS and Rust; builder output has no 16+ hex or base64 run and no privacy key; short URL is the default copy.
- **Mission redaction.** Fixture starmap names replaced in title and objective with Location off; a player contract's title replaced and its objective dropped with Other players' names off, whatever Location says (canary: another player's handle in the objective).
- **Alert text table.** Every rule id in `alerts.default.json` has an entry or is title-only (walk); no table text has a string placeholder; titles come from the rule label, never `HubAlert.text`.
- **Sound (stage 5).** No speech step is ever sent to an overlay; speech plans map to tone steps.
- **Kills (stage 4, if built).** Count only; handle and victim canaries never served.
- **Contract.** Commands in `COMMAND_NAMES` and samples (`UPDATE_CONTRACT_SAMPLES=1`); mock contract matches.

## Contract (relay/LAN layout)

- `app/src-tauri/src/contract/overlay.rs` (types, `OverlayBackend`, `OVERLAY_COMMAND_NAMES`), `mock_overlay.rs`, `real/overlay.rs`, `tests_overlay.rs`.
- TS: `lib/contract/overlay.ts`, `mock-overlay.ts`, `client.ts` `CommandMap`/`COMMANDS`, `Transport.onOverlay` (app window only).
- Commands: `overlay_status`, `overlay_configure {enabled, port}`, `overlay_views`, `overlay_view_update {id, cosmetics?, widgets?, privacy?, alerts?, sound?}`, `overlay_view_duplicate {from, to}`, `overlay_view_reset {id}`, `overlay_url {id, with_options}` (built in Rust from the saved port), `overlay_sample {on}`, `overlay_test_alert {id?}`, `overlay_loader_write {id}` (only if stage 0 needs the loader).
- Event `overlay`: status, connected count per id, total streams in use, sample on/off.
- Config: `[overlay] enabled, port`, and `[overlay.views.<id>]` with keys only where they differ from the preset (defaults stored as no key, like `set_bridge_prefs` / `BridgePrefs` in `crates/starorg-core/src/config.rs`). Unknown ids and keys refused on save.

## Docs to change

- **`docs/privacy.md`**
  - **Network table** row "Stream overlay (OBS) (Settings -> Advanced -> Experimental, off by default)": "Nothing is sent anywhere. It opens a listening socket on `127.0.0.1` only (port 8768 unless you change it). Programs on this PC, such as OBS, can read the overlay data you switched on; other computers cannot reach it."
  - **Lines 173-175** ("only while ... the Live telemetry screen is open ... one exception is the Telemetry bridge"): reword to name two exceptions, the Telemetry bridge and the Stream overlay, each keeping the stream running in the background while on.
  - **New section "Stream overlay (off by default)"**: what each widget serves; the switches and their defaults (earnings and rewards on, the rest off); the balance never; others' names never by default; place redaction is best effort and hides mission text when game data is missing; alerts follow Notifications and use fixed text; nothing stored beyond `config.toml`; no token, and why; and: "OBS draws the overlay into your stream or recording. What you switch on is then part of the video you choose to broadcast; the app sends nothing to the internet itself."
- **`docs/user-guide.md`**: "Stream overlay (OBS)" under Live telemetry: turn on, presets, copy URL (short vs with options), OBS steps with exact field names, privacy switches, sample data, troubleshooting (port in use; blank source = app not running or overlay off; "Refresh browser when scene becomes active"; set "No access to OBS Studio"; "N of 8 connections"; alerts need Notifications on).
- **`docs/telemetry-bridge.md`**: cross-link ("the stream overlay is a separate loopback server; it serves no key presses"), and the crate changes (`default_headers`, `stream_cache_control`, `error_body`, `SseEvent::retry`, `peer_allowed`).
- **New truth note `docs/telemetry-overlay.md`**: routes, events, projections, guard, caps (from the final diff at closeout).
- **`docs/store-listing.md`**: feature line ("A local OBS overlay: ship status, alerts, mission tracker and session stats, transparent, private by default"). "With the default settings the app makes no network request at all" stays true.
- **`SECURITY.md`** scope line; **`AGENTS.md`** layout row; **`docs/Home.md`** and **`docs/README.md`** index entries; **`docs/windows-test-checklist.md`** OBS checks.
- **In the app**: `SettingsRail.svelte` "on this PC only" stays true. The drawer carries the unofficial fan project line, in the app only.

## Terms check (facts for the owner; no legal conclusion)

| Term (short form) | What the design does |
|---|---|
| Free only | No paid gate, no account. Same MIT app |
| Unofficial marking | The drawer carries the unofficial line. Nothing drawn on stream by default (open question 5) |
| Only player-initiated actions | No actions at all: no `POST` route, no path to the trigger gate |
| Telemetry stays on the player's device; no pooling | Data goes only to a loopback socket on the same PC, read by the player's own OBS. No cloud, relay, account or analytics. One PC, one player's stream. The overlay sends no data off the PC: it draws pixels the player chooses to put into their own broadcast, as they already broadcast the game's own HUD |

"Stays on the player's device" is read here as "the data does not leave the PC; a picture the player chooses to stream is the player's own broadcast". An interpretation for the owner to weigh.

## Stages (each compiles, passes its tests and is usable behind the flag)

0. **OBS spike** (no product code; results recorded here). On OBS 31, Windows and Linux: what a failed first load draws; what the crate's empty-HTML 403/503 draws; whether CEF sends `Origin`/`Sec-Fetch-Site` on same-origin `EventSource`; `EventSource` behaviour after server restart and after a 503; autoplay without a gesture; speech synthesis availability; transparency with default custom CSS; `localhost` vs `127.0.0.1`; the default **Page permissions** value; whether a `no-cors` fetch from a Local file (`http://absolute`) reaches loopback; CPU at 4 Hz. Decides the loader file and overlay sound.
1. **Prerequisites and server skeleton.** Prerequisites 1-3 (served-asset module and multi-entry Vite, `background_wanted()`, crate changes). Then the `overlay` feature, `OverlayHost`, `[overlay]` prefs, port checks (and LAN's), guard/header/closure tests, the overlay Vite entry, contract and mocks, a developer-only card.
2. **Projections and two widgets.** `overlay_frame`, `overlay_alert` with the text table and Notifications gate, canary and allowlist tests, SSE events, caps (per-id in app code), heartbeat, the page's reconnect loop and guarded build reload, ship bar and alert pop-ups, sample mode (synthetic stream, no mixing) and test alert, `render-overlay.cjs`.
3. **App UI.** Live page button and drawer, Settings section, preset list with previews, cosmetics, privacy switches with "Shows:", Copy OBS URL / Copy URL with options / Copy size, OBS steps, connections-in-use, custom slots.
4. **Mission tracker and session stats.** `overlay_mission` with fail-closed place redaction and player-contract handling, `overlay_session`. Kills if open question 1 resolves yes.
5. **Overlay sound** (only if stage 0 shows autoplay works and the owner wants it). Plan with `pc_sound`, speech-to-tone mapping, sound route, per-overlay volume and critical-only, drawer audio guidance.
6. **Docs and real checks.** Doc changes, Windows and Linux OBS checks, performance measurement. Then turn the feature on with the owner's yes. **Feature on (2026-12-22, owner: "i need obs and lan released"):** `overlay` (and LAN view's `lan`) in the app crate's `default`, so the installers and the Store's `.msix` (`--features store` adds to `default`) have it; the `[overlay]` switch stays off until the user turns it on. Docs done: `docs/privacy.md` (table row, the Live telemetry exception, section "Stream overlay (OBS) (off by default)"), `docs/user-guide.md` ("Stream overlay (OBS)" lost "coming in a later release"), `docs/windows.md` (firewall note: loopback, no question). The card's "Coming in a later release." is now "Not part of this build." for a build without the feature (`--no-default-features`), which CI keeps compiling and tested. Not done: the Windows and Linux OBS checks and the performance measurement (see "Not verified"); `docs/telemetry-overlay.md`, `docs/store-listing.md`, `SECURITY.md` and `docs/windows-test-checklist.md` from "Docs to change" are not written yet.

Cuttable from a first release: stage 5, custom slots, `ship-card`, `full`, the loader file (if stage 0 shows a transparent failure), Copy URL with options.

## Open questions (recommended default first)

1. **Kills.** Game.log gives no kills for the player today. Derive a count from death lines in `gamelog/people.rs` that name the player as killer (handle matched in memory, number only)? **Recommended: yes, count only, stage 4, if the lines prove reliable on LIVE; until then no Kills row.**
2. **Port.** **Recommended: 8768, never moving**, checked against the game port, bridge 8765 and LAN 8766 (the brief's "8767 when taken" is wrong: the bridge never moves; 8767 is only a LAN doc example).
3. **Earnings on by default?** **Recommended: on, own switch** (deltas, not the balance). Alternative: off with a first-run hint.
4. **Show a replay on stream?** **Recommended: yes, unmarked on stream**, marked in the app. Alternative: hide everything during replay.
5. **"Unofficial fan project" tag on stream?** **Recommended: no by default; optional small tag in `full`.**
6. **Cosmetics: URL or live?** **Recommended: both; short URL is the default copy**, URL values override when present.
7. **Background stream while only the overlay is on?** **Recommended: yes, via `background_wanted()`.** Decided later (39): only while an overlay page is connected, with LAN view's release grace.
8. **Loader file.** **Recommended: only if stage 0 shows a visible error page.**
9. **Overlay sound at all?** **Recommended: not in v1 (cut stage 5)** unless streamers ask. **Decided 2026-12-23 (owner): built**, off by default; see Sound above.
10. **Ship class source.** **Recommended: game data's class display name; `vehicle.state.name` only with the Ship name switch.** With no game data, the class slot is empty.
11. **Alerts with Notifications Off.** **Recommended: follow the bridge's gate (no real alerts), say so in the drawer.** Alternative: an overlay-only alert switch independent of Notifications.
12. **Landing order vs LAN.** **Recommended: after LAN stage 3 merges** (shared served-asset module); fallback: the multi-entry commit on `dev` first.

## Risks

- **CEF differences across OBS versions** (error page, autoplay, headers, page-permission default). Mitigation: stage 0, the Windows checklist, the empty-HTML error bodies; the guard already accepts no `Origin` and `Sec-Fetch-Site: none`.
- **Game text carries private data.** Place redaction is best effort with game data and fails closed without it; player-contract detection depends on game-data givers. Stated in the privacy doc; defaults off.
- **A forgotten switch on.** Mitigation: "Shows:" summary, warning tone, reminder line on the Live page button.
- **Sample mode left on during a real stream.** Mitigation: 5-minute auto-off, off at start, persistent banner.
- **Browser connection limit.** Chromium keeps at most 6 HTTP/1.1 connections per host and profile. While building the render scene, a 7th overlay page on the same `127.0.0.1:<port>` stayed blank until another closed. OBS browser sources probably share one CEF profile, so more than 6 overlay sources open at once (scenes with "Shutdown source when not visible" off) may leave one blank. Not checked in OBS (stage 0). Mitigation: the guide says to use `full` or fewer sources and the shutdown option; HTTP/2 is not offered by the crate.
- **Stream cap reached** with many scenes. Mitigation: per-id cap, "N of 8" in the drawer, shutdown-when-hidden advice, page reconnect loop.
- **Performance on low-end PCs.** Mitigation: budgets, forbidden-CSS test, shutdown advice.
- **A local program reads the overlay stream.** Residual, same as the bridge, less data. Stated.
- **Branch collisions.**
  - Depends on the LAN branch for the multi-entry build and served-asset module (prerequisite 1). Not on `DisplayShell` or the remote transport.
  - `background_wanted()` and the crate changes land as separate commits first.
  - Do not touch `Source::Game`, the passphrase code, the telemetry `Settings.port` default or `bridge_port_problem` (port branch).
  - Uses `BridgeHub`, not LAN's `deliver_event`/`LanTap`.
- **Attribution.** `AGENTS.md` and the user's CLAUDE.md say no AI attribution on commits and PRs; that rule wins.

## Build status (2026-12-21)

Stages 1 to 4 were built on `feat/obs-overlay` behind the app's `overlay` cargo feature, off in every shipped build at the time. Since stage 6 (2026-12-22) the feature is in `default` and every shipped build has the overlay, off until the user turns it on; a build without it (`--no-default-features`: `OVERLAY_AVAILABLE` false, `overlay_status` says `available: false`, every other command answers `not-implemented`, no socket is ever opened) shows "Not part of this build." on the Sharing card. Stage 0 needs a real OBS and was skipped; stage 5 (sound) is cut. Owner request for this round: "lets also start on the obs browser source in parrellel but it might be released after".

What exists:

- `starorg-bridge`: `Config::default_headers`, `stream_cache_control`, `error_body` (`ErrorBody::EmptyHtml`, `EMPTY_HTML`), `SseEvent::retry`, `peer_allowed`; an empty header list keeps the bridge's bytes (pinned by a test).
- `starorg-core`: `[overlay]` in `config.toml` (`OverlayPrefs`: `enabled`, `port`, per-overlay `views` holding only what differs from the preset), `OVERLAY_PORT = 8768`.
- App: `overlay.rs` (`OverlayHost`: sync, refuse, shutdown, status, sample data, test alert, a pump thread at 4 Hz with per-page diffing, per-id cap), `overlay/views.rs` (presets, custom slots, URL builder and parser), `overlay/project.rs` (allowlist projections), `overlay/alert_text.rs` (fixed text per rule id), `served_assets.rs` (manifest closure, generic over the entry), `contract/overlay.rs` + `mock_overlay.rs` + `real/overlay.rs` + `tests_overlay.rs`, `background_wanted()` in `contract/telemetry.rs`.
- Page: `app/overlay.html` -> `src/overlay.ts` -> `OverlayApp.svelte`, `lib/overlay/{types,options,items,cards,stream,state.svelte}.ts`, `components/overlay/Overlay{Bar,Alerts,Mission,Session}.svelte`, its own `overlay.css`. About 44 KB gzip with its shared chunks (budget 120 KB).
- Window: `components/settings/OverlaySection.svelte` on COCKPIT > Sharing (replaces the "planned" line), `lib/stores/overlay.svelte.ts`, `lib/contract/overlay.ts`, `mock-overlay.ts` (`&overlay=on`).
- Tests: crate tests in `crates/starorg-bridge/src/tests.rs`; `overlay/tests.rs` (canary walk over all 256 switch combinations, allowlist keys, no-game-data mission, redaction, router methods, guard cases, headers, served-file closure, ports, port in use, rate, per-id cap, Notifications gate, sample no-mixing, restart); `contract/tests_overlay.rs`; `app/tests/overlay.test.ts` (shared URL fixture `fixtures/overlay-url-options.json`, items, cards, reconnect loop, build reload, source checks, bundle budget); `app/scripts/render-overlay.cjs` (transparency renders and checks).

### Decided by default (owner to confirm)

Each open question took its recommended default; each other choice made while building is listed too.

1. Kills (OQ1): not built. No Kills row until a reliable source exists; the projection never carries `kills` today.
2. Port (OQ2): 8768, never moving; refused when it is below 1024, the game's port, the bridge's or LAN view's.
3. Earnings (OQ3): on by default, own switch (deltas only; the balance is never an input).
4. Replay (OQ4): shown on stream unmarked (`state.link` is `replay`; the page draws as for `streaming`).
5. Unofficial tag on stream (OQ5): none; the unofficial line is in the app's card only.
6. Cosmetics (OQ6): both; the short URL is the default copy and URL values override the saved ones.
7. Background stream (OQ7): yes, through `background_wanted(telemetry_on, bridge, lan, overlay)`.
8. Loader file (OQ8): not built (waits for stage 0).
9. Sound (OQ9): built 2026-12-23 (owner), off by default per overlay; with it, Add to OBS over obs-websocket and the numbered by-hand guide on the card.
10. Ship class (OQ10): game data's display name via a new `telemetry_ship_display_name` hook; `vehicle.state.name` only with the Ship name switch; no game data, no class.
11. Notifications Off (OQ11): the bridge's gate; only Test alert shows; the card says so.
12. Landing order (OQ12): built on the LAN branch (the multi-entry Vite build was there).
13. Entry point (2.0): a page of its own, Cockpit > Stream overlay. As built first: the card lived on COCKPIT > Sharing only. No Live telemetry page button and no Settings > Advanced section were added, to keep edits to shared screens small while other streams change them; both are follow-ups for stage 3's full UI.
14. The card is one overlay at a time (buttons to pick), with privacy switches, the alert filter (33), Copy OBS URL / Copy URL with options / Copy size, Test alert, Duplicate as custom / Reset, Sample data, the OBS steps and the privacy and unofficial lines. No live preview on a checkerboard yet, and no cosmetics editor (size, corner, theme, opacity, scale are set by the URL options or the saved table); both are follow-ups. The cosmetics editor followed (2026-12-23): Look edits Width, Height, Corner, Theme, Plate opacity, Scale, When data stops, On foot (whole ship bar only) and No contract (mission tracker only), with the app's ranges (`COSMETIC_RANGE` in `lib/overlay/options.ts`, pinned against `Cosmetics::valid` by a node test); the "Your handle" switch is no longer offered (21) and is not listed in Shows or the warning (`project::HANDLE_SERVED`). Truth note: [telemetry-overlay](../../telemetry-overlay.md).
15. The card polls `overlay_status` every 2 s while shown instead of a `Transport.onOverlay` subscription; the Rust side emits the `overlay` event, unused by the window for now. This keeps `client.ts`'s Transport and the remote transport unchanged.
16. Heartbeat: a named `beat` event every 15 s, not an SSE comment: `EventSource` hides comments from the page, and the page's own 35 s silence check needs to see it.
17. Build reload: the page reloads once when a later `hello.build` differs from the first one it saw (`sessionStorage` guard per build); `build` is the app version plus a hash of the manifest.
18. Sample data: synthetic values made in Rust (`project::sample_frame`, `sample_mission`, `sample_session`), not `starorg-telemetry`'s synthetic stream (it needs a schema the release app does not load). Auto-off after 5 minutes and when the overlay stops; never mixed with real values.
19. Places: the app has no starmap place list wired to the overlay yet (`telemetry_place_names` returns none), so mission text always fails closed: with Location off the title is "Contract" and no objective is served. A player contract (unknown to game data, or shared) shows as "Player contract".
20. Mission rewards: `reward_auec` has no source in the missions view today, so only the blueprint count is served under Mission rewards.
21. Own handle: no source reaches the overlay (the hub drops People), so the switch exists but serves nothing.
22. Alert titles: from the overlay's own table (`overlay/alert_text.rs`), since `alerts.default.json` rules carry no label; `{value}` is filled from `HubAlert.value` only. Category per rule (ship, combat, mission, session); CrimeStat rules need the CrimeStat switch.
23. Data source: polling `BridgeHub` (frame, alerts, link) at 4 Hz in one pump thread; LAN's `LanTap` is not used.
24. `served_assets.rs` is new and generic; `lan/assets.rs` is untouched (folding LAN onto it is a follow-up).
25. LAN's `lan_port_problem` refuses the overlay's port (8768 or the configured one) as the overlay refuses LAN's; like the overlay, a saved clash does not block turning LAN view off (done on `feat/telemetry-settings`).
26. `full` lays its widgets out on one grid (mission top left, alerts top right, session above the bar at the bottom right, bar along the bottom) so they never overlap at 1280x720.
27. Text is at least 14 CSS px at scale 100 everywhere on the page (labels included), checked by a node test and the render script.
28. Fit to the box: when the asked scale does not fit the source's Width and Height (for example `scale=200` on the 320 x 200 ship card), the page lowers its own scale until every widget fits, never below half the asked scale (`lib/overlay/fit.ts`; measured again when what is drawn changes shape and once the font has loaded, not on every value). At the presets' default sizes and scale 100 it never lowers it (render check).
29. Session stats preset: **360 x 180** (was 360 x 150; six rows did not fit at scale 100).
30. Ship card: in its two-column shape a value goes under its label when the column is too narrow ("QT FUEL" / "12% LOW").
31. A player contract's objective is dropped with Other players' names off, like its title (another player wrote it; it can hold a handle). Leaving armistice (a rough location) needs Location on as well as the Session alert category.
32. Test alert: only with a page of that overlay open (the button waits for one); presses with no page open are not kept; at most 8 wait for the next tick. Test alert ids start above 2^52 so the page reads them exactly.
33. The card's alert filter: lowest severity (Info and up, Warning and up, Critical only) and the four categories per overlay, shown when the overlay has alerts. Changing the port warns that every OBS URL changes.
34. Switching the overlay off is never refused for the saved port, even one refused today (typed into `config.toml`); a new port is still checked.
35. `npm test` skips the bundle budget without a build; `npm run test:budget` builds first and fails without one. CI runs `npm test` only (no build in that job), so the budget is a local check for now.
36. Graphic style (this round): see "Graphic style". The default for new and existing overlays is `graphic`; a saved `style = "text"` keeps the old look. The ship card's QT text moved to the chip row; the hull-fuel preset is 360 x 140 and speed 280 x 210 so they fit at scale 100. The full scene in the render script uses at most 5 sources (the browser connection limit, see Risks); the element presets render in their own scene.
37. Closing the Live page lost the overlay's data (owner report, 2026-12-21): `detach()` kept the stream only for the channel recorded at start-up or at the last switch change, by the bridge's rule (the channel with the telemetry line), so a page streaming any other channel was stopped on release. Fixed as in "Background stream" above; tests: `tests_overlay::the_overlay_keeps_the_pages_stream_when_the_live_page_closes`, `..._keeps_a_channel_without_the_telemetry_line_the_page_streamed`, `tests_telemetry::a_typed_passphrase_stays_with_a_stream_kept_for_the_bridge_and_goes_when_it_stops`, and on the real backend `real_telemetry::the_overlay_keeps_the_pages_stream_when_the_screen_lets_go` (`--features overlay`).
38. A sync after the overlay switch moves that fails writes "Telemetry bridge: stream not started: <reason>" to Activity (it was dropped).
39. The overlay holds the background stream only while a page is connected (the follow-up below, done on the integration branch): see "Background stream". LAN view's hold (`set_on_hold`, `RELEASE_GRACE`, `streams_now`) moved into `crate::stream_hold` and both use it; the overlay calls it on every change of its page list (a page opened, the pump dropping a closed one, the server stopping). The card says "waiting for an OBS page" while listening with none (`lib/overlayCard.ts`; sample `overlay_status_no_page`; the in-browser mock's `&overlay=nopage`). Tests: `tests_overlay::the_overlay_holds_the_stream_only_while_a_page_is_connected` (no stream for the switch alone, a reconnect within the grace keeps the same stream, the last page's leaving stops it after the grace), `..._wants_the_stream_only_while_a_page_is_connected`, `stream_hold::tests::only_0_n_changes_ask_and_a_return_within_the_grace_drops_the_release`, `lan::tests::a_device_and_the_overlay_hold_the_stream_together_until_neither_wants_it`, and `tests/overlay.test.ts` for the badge.

### Follow-ups

- ~~Hold the stream only while an overlay page is connected~~: done (39).

## Links from another program (2026-12-23)

Owner request (2026-12-23), for the OBS plugin (`voidput/starorg-codex-obs`): "a way to send mock data to check it". Chosen over a loopback `POST` route (the server stays read only) and over a preview fed by the plugin (it would copy the page and its event format): three links on the app's existing scheme, `starorg-codex://overlay/sample`, `overlay/sample-off`, `overlay/test-alert`, handled in `deeplink.rs` (`is_overlay_link`, `parse_overlay_link`, `receive_overlay`) before the relay's join-link path. Rules: only while the overlay listens; never turns anything on; no options; a repeated `sample` does not restart the 5 minutes; the window is not shown; one Activity line each. Dev and portable runs now register the scheme when the overlay is in the build, not only the relay. Truth note: [stream overlay](../../telemetry-overlay.md#links-from-another-program). Tests: `deeplink_tests.rs` (the three links, what is not one), `contract/tests_overlay.rs` (acts only while listening, nothing but the sample switch moves).

## Not verified

- Stage 0, every OBS/CEF behaviour: what a failed first load draws; what the empty-HTML 403/503 draws; whether CEF sends `Origin`/`Sec-Fetch-Site` on a same-origin `EventSource`; `EventSource` after a server restart and after a 503; autoplay without a gesture; speech synthesis; transparency with OBS's default custom CSS; `localhost` vs `127.0.0.1`; the default Page permissions value; a `no-cors` fetch from a Local file reaching loopback; CPU at 4 Hz.
- The CPU and memory targets (stage 6), on Windows and Linux.
- The real backend end to end: the overlay with a real game, real alerts and the real missions view (unit and loopback tests only; the renders use a stand-in stream).
- The reconnect behaviour in a real browser against the real `OverlayHost` (the loop is unit-tested with stand-ins).
- The reliability of a kills count from Game.log (not built).
- The graphic style with real game data: real shield face counts and order (F1 = front is assumed), real lamp words, how high the relative speed scale settles, the maker frame on real classes. Renders use the stand-in stream.
- Contrast is computed from CSS colours composited through the plates, not measured from pixels; the outline/shadow helps beyond the number.
- The 6-connection limit in OBS's CEF (seen in Chromium only).

## Review notes

Review of the previous draft (32 points). Applied:

- **1** LAN dependency: new Prerequisites section; preferred order after LAN stage 3, with a fallback; risk line corrected.
- **2** Closure test: now "only the overlay closure answers; shared chunks belong to it".
- **3** HEAD: overlay is GET only; HEAD in the 405 list.
- **4** Crate changes: new "Crate changes" section (`default_headers`, `stream_cache_control`, `SseEvent::retry`) with crate tests; "stays unchanged" removed.
- **5** Error text on stream: `ErrorBody::EmptyHtml` plus render tests for 403/404/503.
- **6** Reconnect: the page owns its reconnect loop; `overlay.rs` sends the heartbeat.
- **7** Per-id cap in app code via the `sse` open closure and `is_closed()`; 8-stream budget noted and surfaced in the drawer.
- **8** Glance bar: separate `overlayBarItems`; G and hydrogen added; class not from `ship.name`; `vitals` always present; "faces summed" dropped.
- **9** `place`/`crime_stat` absent from `bar` unless switched; canary checks served JSON.
- **10** `sessionItems` not reused; `overlaySessionItems` with pinned ids.
- **11** Helper names corrected (`severityTone`/`severityLabel`, `auec`/`objectivesText`, `playSteps`); icon map local.
- **12** Severity written `warn`.
- **13** Notifications gate followed, stated in the drawer, open question 11.
- **14** No speech on stream: speech steps mapped to tones; speech in stage 0; test added.
- **15** Alert title from the rule label in `alerts.default.json`; `{value}` from `value: Option<f64>`.
- **16** Data source: `BridgeHub`; frame parsed with `starorg-telemetry` in `overlay_frame`.
- **17** `background_wanted()` named, as its own commit first.
- **18** Peer test: `peer_allowed` seam added to the crate, unit-tested.
- **19** Guard described as the `BridgeServer` guard, not a function call.
- **20** Loader origin is `http://absolute` (cross-site, 403 is still an answer); wording, test and stage 0 updated.
- **21** Page permissions: "set to No access to OBS Studio"; default added to stage 0.
- **22** Build reload guarded with `sessionStorage` per build; off in dev.
- **23** Location redaction fails closed without game data; givers all treated as players; canary case added.
- **24** Privacy wording reconciled (earnings/rewards on, the rest off); privacy.md lines 173-175 reworded to two exceptions.
- **25** `BigGauge` not reused; render check bans width/height transitions.
- **26** Standalone `EventSource` reader, not `Transport`; source test against importing `client.ts`.
- **27** Sample data from `starorg-telemetry`'s synthetic stream; no mixing with real data, tested.
- **28** Short URL is the default copy; "Copy URL with options" second.
- **29** Ports confirmed; `lan_port_problem` gains the overlay port; live port read at call time.
- **31** Kills read People's death lines as a named exception; canary for handle and victim names.
- **32** Missing tests and docs added (error-page renders, over-cap/unknown-id recovery, no speech, absent keys, no-game-data canary, bridge doc records crate changes).

Rejected or no change:

- **30** No change needed (claims confirmed); the nit about `SessionPanel`'s location is moot since the sources list below no longer places it.
- None of the review points were rejected outright. Spot-checked on `origin/dev` while writing: `Router` methods (no `head`), `STREAM_HEAD` and `busy()` text in `server.rs`, inline `is_loopback()` in `accept_loop`, and `glanceItems`' title, `vitals.health` read and item set.

Sources: `origin/dev` `docs/telemetry-bridge.md`, `docs/privacy.md`, `docs/plans/specs/telemetry-display-window.md`, `alert-sounds.md`, `crates/starorg-bridge/src/{server,router,reply,request}.rs`, `crates/starorg-core/src/config.rs`, `app/src/lib/{telemetry,session,missions,telemetryAlerts,alertSound}.ts`, `app/src/components/telemetry/{GlanceBar,BigGauge,SessionPanel}.svelte`, `app/src-tauri/src/{bridge,telemetry_hub}.rs`, `app/vite.config.ts`; `origin/feat/telemetry-lan-view` `docs/plans/specs/telemetry-lan-view.md`, `app/src-tauri/src/lan/{project,assets}.rs`; `/tmp/claude-1000/s/852348008404/scratchpad/lan-view-plan.md`.
