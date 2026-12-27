---
title: "Telemetry bridge: the local HTTP routes the app serves"
tags: [docs]
updated: 2026-12-24
---

# Telemetry bridge: the local HTTP routes the app serves

The telemetry bridge serves the app's live telemetry over plain HTTP on this PC. It is a port
of the bridge in `sc-telemetry` (`sctelemetry.server`, commit `9d74f91`,
its `docs/telemetry/api-spec.md` section 8). It exists for two local clients that read it
unchanged: the OpenDeck plugin (`sctelemetry-opendeck`, Stream Deck keys) and the Edge Dash
plugin. This note lists what the app serves, how, and what it does not serve. The user side is in
the [user guide](user-guide.md#telemetry-bridge) and the data side in
[privacy](privacy.md#telemetry-bridge-off-by-default).

Code: `crates/starorg-bridge` (the HTTP and event-stream transport), `app/src-tauri/src/bridge.rs`
(the routes and the server's start and stop), `app/src-tauri/src/telemetry_hub.rs` (the shared
latest state the routes read). Plan: [sc-telemetry port](plans/specs/sc-telemetry-port.md), steps
D1 to D8.

## When it listens

The bridge is the built-in plugin `tools.starorg.bridge` ([user guide](user-guide.md#plugins)): its
switch and settings are under Settings > Add-ons > Plugins > **Telemetry bridge**. The switch is
`[bridge] enabled`, as before; nothing else changed: same routes, same port, same rules below. With Live
telemetry off the row reads "Waiting", and a port that cannot be used is its own waiting
reason.

- **Off by default.** Settings > Add-ons > **Telemetry bridge** turns it on; its settings are
  there, on Live > Sharing > Programs on this PC and, while it is on, under **Telemetry
  settings** on the Live telemetry page. The switch
  and the port are saved in `config.toml` (`[bridge] enabled`, `[bridge] port`).
- It listens only while three things are true: the bridge switch is on, **Live telemetry** is
  on, and a game channel is set up for Live telemetry (the offered channel with the telemetry
  line in its `USER.cfg`). The stream for that channel then runs even with the Live telemetry page closed.
- It stops when either switch goes off and when the app quits.
- Address: `127.0.0.1` only, never `0.0.0.0` or a network address. Other computers cannot reach
  it.
- Port: `8765` unless changed (1024 to 65535, not Live telemetry's own port). If another
  program holds the port, the bridge stays off and Settings says **Port in use**. It never moves
  to another port by itself, because both clients look only at `8765` (or the port set in their
  own settings). A port outside that range or equal to Live telemetry's, typed into
  `config.toml` by hand, is checked again whenever the bridge would start: the bridge stays
  off, no stream runs for it, and Settings shows it as failed with the reason.
- While it listens, the stream it needs keeps running with the Live telemetry page closed,
  so relay sharing, same-PC alerts and shard history (each only if its own switch is on) keep
  running with the screen closed too.
- The command-line tool and the MCP server never start it and do not link its code.

## How requests are checked

- `Host` must be `127.0.0.1:<port>` or `localhost:<port>`. A browser `Origin`, when sent, must
  be `http://` plus one of those. Anything else gets `403`. This stops DNS rebinding: a web page
  cannot reach the bridge through a name of its own.
- `Sec-Fetch-Site`, when sent, must be `same-origin` or `none`; anything else gets `403`.
  Browsers send no `Origin` when a page on another site loads an image or a script, but every
  current browser sends this header, so such a page cannot make a route run. The two clients
  send none. A repeated `Host`, `Origin`, `Sec-Fetch-Site` or `Content-Length` gets `400`.
- No token or password. Neither client can send one, so any program on this PC can read
  the routes while the bridge is on.
- Limits: 32 open connections, 8 open event streams (more get `503`), 16 KB of request head
  (`431`), 10 s read and write timeouts, and 10 s for the whole request from the moment it is
  accepted, however slowly it trickles in (`408`, or the connection is cut). A request with any
  `Transfer-Encoding` gets `411` (only a `Content-Length` body is read). Every answer closes
  its connection.
- Every route is `GET` except `POST /api/trigger`. Another method on a served route gets `405`.

## Routes served

| Route | Returns |
|---|---|
| `/` | A short static HTML page for someone who opens the address in a browser: what the bridge is, where to turn it off, and the routes below. No data, no port, no script or style; `Content-Security-Policy: default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy: same-origin`. The `Host`, `Origin` and `Sec-Fetch-Site` checks above apply to it too, so a link from another site gets `403`. |
| `/events` | `text/event-stream` at `200`. One unnamed `data:` event with the `/api/snapshot` body as soon as a client connects, then one on every change and at least one a second (OpenDeck reconnects after 5 s of silence). Named `event: alert` events carry `{"seq", "kind": "toast", "alert"}`, only while Notifications is not Off. No other named event. |
| `/api/snapshot` | `{status, source, hz, frames_total, age_s, stale, events[], frame, sample, session, signals, medical, people, capabilities, context, sentinels}`. `frame` is masked (below). `people` is always `null`. `session` and `signals` are the public views below. While Notifications is Off, `events` leaves out the `ALERT` events (they come back when it is turned on again). |
| `/api/session` | `{session}`: channel, build, shard and region, star system, join time, queue, hub link, disconnect count and last cause, load and login seconds, `log_age_s`. Times are Unix seconds. `location_id` is `null`; `has_server_address` and `has_session_ids` are always `false`. `null` while Game.log is not read. |
| `/api/signals` | `{signals}`: zone, armistice, jurisdiction, nearby ship classes `{class, display, count, first_seen, last_seen}` with their counts, and your own ship's class. No entity id. `null` while Game.log is not read. |
| `/api/history` | `{interval_s: 0.25, t[], series}` with all eight series (`speed`, `g`, `heart_rate`, `shield`, `boost`, `vsi`, `hydrogen`, `hull`): 4 samples a second for 180 s, `null` while the feed is stale. |
| `/api/actions` | `{actions[], dangerous[], source}`: the actions the game lists as triggerable, each with `keybind: null`, and the 9 dangerous ones. `ETag` and `304`. A non-empty list is kept for 30 s, an empty or failed one for 5 s; asking again then lists the actions from the game (a read, nothing is pressed). |
| `/api/action-states` | The action-state map, verbatim ([control states](telemetry-controls.md)). `ETag` and `304`. |
| `/api/control-states` | `{controls[], frame_age_s, stale}`: every mapped action resolved against the latest frame. |
| `/api/context` | `{mode, master, ship, vehicle_type, since}`: the debounced game context. |
| `/api/medical` | `{downed, downed_since, injuries[]}`, also in the snapshot as `medical`. `downed` is set by the game's `ACTOR_DOWNED` event and ends with a death, a spawn or respawn, another session or a new stream; `downed_since` is Unix seconds. The game sends no "revived" event, so after a revive by another player `downed` stays `true` until one of those; the event has not been seen in a current build. `injuries` are the ones the game last reported in Game.log, one per body part in body order (`head`, `torso`, `left_arm`, `right_arm`, `left_leg`, `right_leg`), each `{part, severity, tier, since, stale}`: `severity` is `minor`, `moderate` or `severe`, `since` the time of its last notice, `stale` true 1800 s after it. They are "last reported", not "current": nothing in a current build says "healed", and an empty list does not prove you are unhurt. `null` while Game.log is not read. |
| `/api/ship` | `{class, capabilities: {class, caps} or null, gamedata: null}` for the current vehicle. |
| `/api/ships` | `?class=CLASS` -> `{class, capabilities, gamedata: null}`, `404` when game data does not know the class. No query -> `{classes[], gamedata: null}`. |
| `/api/alerts` | `{recent[], active[], rules[], boot, notifications}`: the last alerts, newest first (`?n=` up to 50), the ids of rules whose condition holds now, a summary of each rule, the id of this app run. While Notifications is Off, `recent` and `active` are empty. |
| `/api/missions` | With Read Game.log events and Missions on: `{available: true, server: {health: {level, score, reasons[], inventory_fail_pct, inventory_requests, disconnects_1h, hub_down}}}`; `level` is `ok`, `degraded`, `bad` or `unknown`, `score` 0 to 100, up to three reasons. The score includes the game's debug ping, packet loss and server fps terms when a live frame carried them in the last 30 s (no new field). Otherwise `{available: false}`. When Game.log has been quiet for 5 minutes and no live frame comes, the game counts as closed and `level` reads `unknown` (unless a drop is in the last hour). Nothing else of the missions: no contract, run, cooldown, amount or shard name ([missions](telemetry-missions.md)). |
| `/api/refinery` | The refinery orders you typed in on the Mining page, as saved now: `{available: true, orders[], ready, due, running, next_ready_at}`. Each order is `{id, station, status, ready_at, left_s}`: `status` is `ready` (Game.log or you said so), `due` (its time is up) or `running`; `ready_at` and `next_ready_at` are Unix seconds, `left_s` whole seconds (0 unless running). READY first, then due, then running soonest first. `ready`, `due` and `running` count them; `next_ready_at` is the soonest running one or `null`. Your ores and note are not served. `{available: false}` when the app cannot read the orders file. Not in `/events`: ask again every few seconds. |
| `/api/timers` | The Timers page, worked out from this PC's clock; it needs no stream and no game. `{available: true, hangar, countdowns[], vault}`. `hangar` is `{open, changes_at, left_s, lights[], timing: {source, patch, offset_s, set_at}}`: `lights` are five of `green`, `red` or `off`; `source` is `built_in`, `offset`, `just_opened` or `just_closed`, `set_at` when you corrected it (else `null`). Each started countdown is `{id, name, status, ends_at, left_s, implodes}`, `status` `running` or `done`, soonest first; ones not started are left out. `vault` is `{open, changes_at, left_s}` once you started it, else `null`. Times are Unix seconds, `left_s` whole seconds rounded up. `{available: false}` when the app cannot read its timers file. Not in `/events`: ask again every second or at `changes_at`. |

### Key presses: `POST /api/trigger`

Refused unless **Allow key presses from the bridge** is on (Settings > Add-ons > Live telemetry >
Bridge, off by default, `[bridge] allow_triggers`) on top of **Allow game actions**
in Live telemetry. The body is `{"action_name", "hold_ms"?, "confirm"?}` as JSON, at most
1024 bytes. Every answer is `{"status", "message"}`. Checked in this order:

| Check | HTTP | `status` |
|---|---|---|
| `Host` or `Origin` not this server's own | `403` | `FORBIDDEN` |
| `Content-Type` not `application/json` | `415` | `UNSUPPORTED_MEDIA_TYPE` |
| Body over 1024 bytes (or chunked: `411`) | `413` | `PAYLOAD_TOO_LARGE` |
| Not JSON, not an object, `action_name` not 1-64 of `a-z 0-9 _`, `hold_ms` not `null` or an integer 1-10000 | `400` | `BAD_REQUEST` |
| "Allow key presses from the bridge" off | `403` | `FORBIDDEN` |
| A dangerous action not ticked in Settings, or ticked but sent without `"confirm": true` | `409` | `CONFIRM_REQUIRED` |
| "Allow game actions" off | `403` | `FORBIDDEN` |
| The game does not list the action | `200` | `TRIGGER_GAME_ACTION_STATUS_UNKNOWN_ACTION` |
| A hold on an action that cannot be held | `200` | `TRIGGER_GAME_ACTION_STATUS_HOLD_NOT_ALLOWED` |
| The last press of this action still waits for the game (from any client, the Live telemetry page included) | `429` | `RATE_LIMITED` |
| The last press of this action was answered under 1 s ago | `429` | `RATE_LIMITED` |
| The call failed (no stream, a replay, the game gone, a timeout) | `502` | `BRIDGE_ERROR` |
| Otherwise, the game's answer | `200` | `TRIGGER_GAME_ACTION_STATUS_<NAME>` |

- The dangerous actions are the 9 in `/api/actions` `dangerous`. A client's `"confirm": true`
  alone never counts: the user must have ticked that exact action under **Dangerous actions
  programs may press** (`[bridge] approved`, none by default). The Live telemetry page keeps
  asking the user before these, whatever is ticked.
- Presses go through the same gate as the screen's buttons: one in flight per action across
  all clients, and the 1 s wait counts from the game's answer, not from the press.
- With the synthetic stream the synthetic game answers (its messages start with `mock:`);
  nothing reaches a game. A replay has no game: `502`.

The JSON shapes follow what the two clients read in sc-telemetry's answers, field for field.
Fields the app does not have are `null`, never left out.

### Masking

Every frame served (in `/api/snapshot` and every `/events` snapshot) is a copy with two fields
removed: `actor.state.uec_balance` (your wallet) and `actor.state.player_name` (your handle).
There is no switch for this. Edge Dash reads neither. The OpenDeck plugin's **BALANCE** key
reads `uec_balance`, so it shows `N/A` with this bridge. The People roster is never served.

Everything else in the frame is served as the game sends it, including fields sc-telemetry's
own API notes call private (`FRAME_SERVED_AS_SENT` in `bridge.rs`, pinned by a test):

- `actor.state.tracked_contract`: the tracked mission's id, title, giver and objective text,
  which can name another player (the OpenDeck mission keys read it);
- `vehicle.state.name` and `actor.state.seat_name`: these can end in the game's entity id, and
  on newer builds the ship's name can be one the player chose (the OpenDeck ship key reads
  `vehicle.state.name`);
- `game.debug.shard_id` and `game.debug.shard_name` (the OpenDeck shard key reads them);
- `header.game_time_unix_ms`.

The "no entity id" of `/api/signals` is about that route only; the frame beside it can carry
entity ids in those names.

## Not served

These sc-telemetry routes answer `404` (a `POST` or `PUT` to them may answer `405`):

| Route | Why not |
|---|---|
| `/missions`, `/stats`, `/favicon.ico` | There are no web dashboard pages; the Live telemetry page is the dashboard. |
| `/api/session/private` | The server address, port and session ids are never read into the app. |
| `/api/people`, `/api/people/settings`, `/api/people/cache` | Handles stay in the app's memory; there is no online org lookup. |
| `/api/missions/ship`, `/api/stats` | Mission details and stats stay in the app; only the server health of `/api/missions` is served. |
| `/api/shield-faces` | The shield face data file is not ported. |
| `/api/alerts/rules`, `/api/alerts/test`, `/api/alerts/mute`, `/api/alerts/audio`, `/api/alerts/audio-client` | Alerts are changed only in the app; the bridge plays no sound. |

Also not ported: `?client=ID` audio routing on `/events`, bridge-side sound and speech, the
`--mock`, `--replay`, `--grpc` and `--host` options.

## Activity

Activity notes:

- the bridge started listening (`127.0.0.1:<port>`), stopped, or could not start (once per
  reason; a port in use is noted once, not on every retry);
- a change of "Allow key presses from the bridge" or of the ticked dangerous actions (action
  names only);
- every accepted `POST /api/trigger` (`200`) as `Telemetry bridge: key press <action>:
  <STATUS> (<HTTP>)`, with the hold when one was asked. The action is named only when it is a
  valid action name; otherwise `?`. Nothing else the client sent is written (no header, no
  message);
- refusals in the same form, but after one refused request the next ones for 10 s are only
  counted, and go out as one line (`Telemetry bridge: <N> more key presses refused ...`) when
  the 10 s are over or the bridge stops. A web page can send refused requests (`403`) as fast
  as it likes; this keeps them from pushing the user's own history out of Activity (it keeps
  500 lines).

It never notes a read, a client or a stream tick, and no line names a shard, a handle or an
address other than `127.0.0.1`.
