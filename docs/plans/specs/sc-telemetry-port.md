---
title: Port sc-telemetry and its local bridge into the app
tags: [docs, plans, specs]
status: draft
updated: 2026-12-18
---

# Port sc-telemetry and its local bridge into the app

Draft from a read-only comparison of `~/git/sc-telemetry` with this repo, 2026-12-18. Port from the fixed base: sc-telemetry commit `9d74f91` (the comparison read the working tree that became that commit). Nothing here is built. Decided by the user so far: most or all of sc-telemetry moves here; the HTTP bridge is off by default and opt-in. Everything under Decisions is a recommendation until the user answers it.

## Summary

Port plan sc-telemetry -> starorg-codex, built from the five area maps only (no files re-read, nothing run, nothing changed).

Shape: 6 tracks, 38 steps. Track A (Game.log parser gaps), B (control-state resolver + ship caps), C (alerts + context) are pure, small, mostly parallel, and need few decisions. Track D (loopback bridge) and Track M (missions/stats) are both L and blocked on user decisions; S0 records those first. Track Z closes out.

Order: S0 -> A/B/C in parallel -> D read-only bridge (D1-D6) -> consumer smoke on a side port -> port 8765 handover -> D7 trigger over HTTP -> M missions -> Z.

ALREADY IN CODEX, DO NOT PORT:
- gRPC client, reconnect 1-10 s, loopback-only address, passphrase read (client.rs, live.rs, starorg-core telemetry.rs)
- frame JSON shape (json.rs), Frame/Snapshot/Throttle (frames.rs), history, record/replay, mock
- frame-rule alert engine state machine (baseline, settle, stale, guard, on_entry, debounce, deferring cooldown, supersedes, 3-valued conds), overrides, AlertHub, webview toasts/tones/speech
- Game.log: session fold, signals (nearby, zone, seat release, corpse, QT route, deaths, vehicle destroyed), tail with rotation, people local half, stints + history.json + backfill, mock lines
- TriggerGate (allowlist, holdable, regex, hold range, debounce, dangerous confirm), normalise_actions
- contract game data (Contract, Wait, BlueprintPool), blueprint log scan, finder by mission: replaces codex.py entirely

NEVER PORT (drop or leave in sc-telemetry):
- codex.py (subprocess to codex's own binary)
- statsdb.py SQLite engine (recompute from capped JSON instead)
- shipcaps file candidates, env var, mtime poll, cache file; gamedata_hub network fetch
- /api/session/private and the 4 private session fields; Reveal control
- gRPC address read from Game.log; paths.find_sc_dir auto-detect
- --host 0.0.0.0, --grpc to non-loopback
- RSI org lookup (stays a separate spec item with its own network switch)
- OS audio/TTS subprocess sinks, AudioRouter, bundled WAVs
- PUT /api/alerts/rules, user JSON rule patch file
- static dashboard pages (index/missions/stats html)
- --show-balance
- channel-follow exit code 75 (becomes in-process stream restart)
- ship_view/vitals_view/flight_view from missions.py
- JS-number emulation layer in controlstate.py (if decision 8 goes as recommended)

Hard rules for every step: synthetic fixtures only; no handle, balance, entity id or passphrase in tests, logs, Activity or docs; nothing telemetry- or bridge-related reachable from starorg-cli or starorg-mcp; no new outbound request.

## Steps

| Step | Size | Needs | Scope |
|---|---|---|---|
| S0 decisions + spec drafts | S | - | Docs only. Record user answers to the decision list in docs/decisions/. Draft docs/plans/specs/telemetry-bridge.md and docs/plans/specs/missions.md (status: draft). Update docs/plans/specs/live-telemetry.md 'Still open' list to point at them. Add tracking issues + now/todo.md lines. Update Home.md / README.md indexes. No code. |
| S1 land or park in-flight branch | S | - | Working tree on feat/mission-rewards-details has uncommitted edits in files this plan touches (app/src-tauri/src/telemetry.rs, contract/types.rs, contract/schema.rs, samples.gen.json, starorg-core telemetry.rs, starorg-gamedata domains/missions.rs, gamedata.golden.json). Commit/merge that work before any port step starts, so port steps branch from a clean base. User action, not agent. |
| A1 Game.log parser: 5.0 hub + login queue | S | S1 | session.rs: match `<CHubClient> connected/disconnected - status[N]` beside `<Hub>` (other CHubClient lines must not count); `[LegacyLoginQueue] {STATE} LoginQueue[N]` (READY clears queue, other states set name 'legacy' + position, no ETA, one queue event per position change). Substring/between parsing, no regex crate. Tests from test_parse_chubclient_hub, test_legacy_login_queue, hub first-connect-is-not-news. Mark non-READY wording unverified in a comment, as the source does. |
| A2 Game.log parser: load seconds, login seconds, pu token, fuel-request line | S | S1 | session.rs: keep seconds from `closed after N seconds` as last_load_s (repeat screen for same place updates timing only, no new system event); `<CLoginSession> [CompleteAuthentication] {success} ... in N.NNs` -> login_s (failure line ignored, handle never stored in session); `pu` token -> 'Persistent Universe' (also stops stints recording 'pu' as a system; check stints row identity unaffected). signals.rs: also read `Player Requested Fuel to Quantum Target - Local`. Tests: test_load_time_kept_when_place_repeats, test_login_time_never_keeps_handle, test_pu_loading_token_is_named, plus missing coverage (fmt_secs table, parse_shard table, menu-before-join not a leave, mid-stream Log started, bad UTF-8). |
| A3 SessionView fields through contract + UI | S | A1, A2 | Add to SessionView: queue_name, queue_at, hub_status, hub_at, last_disconnect_cause, last_disconnect_at, last_disconnect_uptime_s, last_load_s, login_s. NOT location_id unless needed; never address/port/session ids. Thread through app/src-tauri contract types, app/src/lib/contract/types.ts, mock.ts, samples.gen.json, EventsPanel session card. Keep existing test that private fields are absent from the serialized view. |
| A4 own ship from telemetry vehicle | M | A2 | Host passes vehicle name + class_name per frame into the Game.log reader (set_telemetry_vehicle equivalent). Implement the own-ship rule chosen in decision 17 (recommended: source rule: telemetry and seat release, newest change wins, ties to telemetry; quantum-target lines only a hint adopted when class matches). Add own_ship.source. Port the 3 route-hint tests with fake ids. Entity ids stay inside the reader, never in views. |
| A5 log age + second line consumer hook | S | S1 | tail.rs: keep file mtime, expose log_age (seconds since Game.log last written). mod.rs: extension point so a second fold (missions, later) sees every non-session line, session events, and log resets, plus an is_own_ship test that does not export ids. No behaviour change yet; unit tests for the hook order and reset. |
| A6 structured fields on LogEvent | S | A3 | Add typed extras per EventKind (QtArrived: class + self; NearbyShip: count/class/classes; Zone: kind; CorpseItems: count) beside the detail text. Needed by event-rule alerts (C4) and bridge events list (D2). Privacy rule unchanged: no entity id, address or handle in any field. Contract types + samples updated; EventsPanel unchanged. |
| B1 embed action_state_map.json + integrity tests | S | S1 | Copy map to crates/starorg-telemetry/data/action_state_map.json, include_str, typed serde model (groups, stateless, kinds, sub, alt_path, path_by_master, absent_label, known_issue, format, note, caution, caution_unless, verified). Tests = pins from test_dashboard_js.py: verified flags (15/20), caution list (8 groups), stateless globs, no action in two groups, counts 35 groups / 100 actions / 25 stateless. Do not merge stateless list with DANGEROUS. |
| B2 path walker + resolver in Rust | M | B1 | New crates/starorg-telemetry/src/controlstate.rs, pure, no I/O: get_path (dotted, `[*]` fan-out, index, length), group_path, state_for (6 kinds), sub/pending, alt_path, lit rules, caution + caution_unless (typed strict equality), tone precedence caution > lit > state tone > pending > muted, resolution order NO DATA / NO SHIP / NO <CAP> / absent_label or N/A / label, MODE_CAP gate table, glob_match, index_map, action_state, control_states (index order). Keep `on`, `reason`, `available`. Port the 6 non-node tests of test_controlstate.py on synthetic frames. Per decision 8: no JS emulation layer; instead commit golden vectors generated once from actionstate.js (6 frames x 2 caps) as a JSON fixture and assert [text,tone,lit,caution,unverified,group,nocap] equal; number formatting cases (12.25 -> 'peak 12.3 G', -0.04 -> '0', 2.45 -> '2.5', FLT_MAX absent) pinned as explicit tests. |
| B3 ship capability derivation | S | S1 | Pure function over the existing Ship/Loadout model: mining, salvage, refuel, tractor, guns, scan, quantum, qed, emp, missiles, cargo, cargo_scu. Rules from shipcaps.derive_caps (weapon type, role substring, presence of radars/quantum drives/enforcement/racks/turrets/grids, cargo total); variants sharing a class OR-merge; lookup by telemetry class_name == record name minus `EntityClassDefinition.`. No files, no env var, no cache, no fetch. Lives in starorg-core only if it stays a pure function with no new dependency (CLI links core); otherwise in starorg-telemetry taking &Ship. Port derivation cases from test_shipcaps.py with synthetic ships. |
| B4 mock frame covers all kinds | S | B1 | mock.rs: add ifcs availability objects, master mode + spooled flag, annunciator enums, doors, weapon settings, operator_mode, g_meter, weapons[*].ready_to_fire, so every map kind renders in mock mode. Mock action list extended to match. Synthetic class name only. |
| B5 control-states contract command | M | B2, B3 | New Tauri command (telemetry_control_states) returning {controls, frame_age_s, stale} resolved in Rust from the host's latest frame + caps; separate command, NOT on the 10 Hz telemetry event (payload ~4x a snapshot). Types in contract/telemetry.rs, types.ts, schema, mock.ts, samples.gen.json. Remove hard-coded actionState() in app/src/lib/telemetry.ts and its 4 assertions, replace with tests on the new shape. Grep all callers of actionState first. |
| B6 ActionsPanel rendering rules | M | B5, B4 | ActionsPanel.svelte: tone colours with text always present; `?` marker + tooltip for verified:false; known_issue / note text; NO DATA / NO SHIP / N/A / NO <CAP> shown; FAILED on a known-issue group reads UNSUPPORTED and parks the group N/A per ship class until Refresh; press feedback owns the button 1.5 s; capability label only, button stays pressable (decision 10); notes line for touch with aria-describedby. Poll the command at ~1 Hz only while the panel is visible (primitive deps, abort on unmount). New truth note docs/telemetry action-state-map + index entries; fix live-telemetry.md lines on 'verified groups'. |
| B7 sync DANGEROUS list | S | S1 | trigger.rs: add v_jettison_volatile_cargo (9 entries, matches source). Test pins the sorted list. ActionsPanel destructive colouring follows automatically; check. |
| C1 alerts: derived values + top-level not | S | S1 | alerts.rs: $hunger, $thirst (cur/max clamped 0..1, only when max > 0), $decoys, $noise (sum of countermeasure amount by type suffix; absent type = no value). Trigger::Composite accepts `not`. Tests: derived-value cases, countermeasures by type. |
| C2 alerts: 17 missing frame rules + reconcile 3 | M | C1 | alerts.default.json: add health_half, hunger_low/critical, thirst_low/critical, radiation_critical, body_cold(+critical), body_hot(+critical), decoys_empty, noise_empty, crimestat_raised/high, server_fps_low, ping_high, packet_loss, each with a codex `unit`. Apply decision 11 to quantum_low, radiation, health_low supersedes. Port rule-family tests: radiation tiers, body temp bands, countermeasures pilot-only + seat-entry fill, crimestat, game.debug rules, food/drink/health tiers, no health_low at death, quantum_seen per vehicle, on_entry, scope baseline after exit. game.debug rules marked unverified (no real frame has carried it). Settings UI override list picks up new ids; check it scales. |
| C3 alerts: active_now | S | C1 | Engine exposes ids of frame rules whose condition holds now; cleared on stale frame. Surfaced in alerts_view for the webview and later /api/alerts `active`. Test from source active_now case. Skip max_eval_hz limiter (host already throttles) unless D3 raises the frame rate; note in spec. |
| C4 alerts: Game.log event rules | M | A6, C1 | Trigger::Event + evaluate_event over LogEvent (kind match, typed-field `match` equality, max age 30 s on wall clock, cooldown only). Per decision 19: no regex crate; rules match on EventKind + typed fields from A6, not on source detail strings (texts differ). Templates {detail},{count},{class},{kind},{text} fed only from sanitised codex fields; test-alert sample fields. Add 10 rules: leaving_armistice, session_join, session_dropped, session_hub_down, session_hub_up, session_queue, qt_arrived, you_died, you_down, corpse (disabled, info, no speech: data wins over the source doc table). Host: feed Game.log events to AlertHub when both switches are on; still nothing while Notifications is Off; replay still fires nothing. Tests: event match, age, cooldown, corpse burst vs death. |
| C5 verify frame events on a current build | S | - | Check on one real session (user runs, agent reads only field names from a recording) whether raw frame JSON carries events.events[].type GAME_EVENT_TYPE_*. Outcome decides if the context fast path and role-memo clearing ship (C6) or only the plain hold. No value copied anywhere. |
| C6 context tracker | M | C5 | New crates/starorg-telemetry/src/context.rs, pure, clock injected (wall clock for `since`): context_of (offline, loading, menu, onfoot, eva, pilot, gunner, crew; vehicle_type; master; ship = class_name preferred, else name with trailing id stripped and charset-limited), new_events (baseline, restart), ContextTracker (hold 1.5 s, offline hold 5 s, fast window 2 s, sticky role memo). Frame-event de-dup (per-type counts vs previous frame) as a small helper. Port the 7 tests of test_context.py. If C5 says frames carry no events: ship hold-only and skip the fast-path tests with a note. |
| C7 alerts truth note | S | C2, C4 | docs: alerts note with default-rules table generated from the data file (fixes source drift: corpse row, missing session/death rows), verified/unverified marks, differences kept on purpose (opt-in, no replay alerts, webview audio only, no user-authored rules). Index entries. |
| D1 bridge crate skeleton: loopback HTTP + SSE plumbing | M | S0 | New crate crates/starorg-bridge, depended on by app/src-tauri only. std::net, thread per connection like starorg-mcp http.rs, no new HTTP dependency (keeps deny.toml / notices unchanged). Bind 127.0.0.1 only, fixed configurable port, clear 'port in use' error, no fallback port. Exact Origin + Host guard (own host:port for 127.0.0.1 and localhost), head/body caps, connection cap, timeouts, long-lived text/event-stream responses with disconnect detection, ETag/If-None-Match/304 helper (sha256 of canonical JSON, first 32 hex). Do not add routes to the MCP server; share code only by copying or a later extraction. Tests: guard (rebinding Host rejected), caps, 304, SSE content-type exactly text/event-stream at 200, stream ends on drop. Extend ci.yml cli-deps: starorg-cli and starorg-mcp trees must not list starorg-bridge or starorg-telemetry. |
| D2 host hub: shared latest state | M | C6, B3, A6 | app/src-tauri telemetry.rs: second consumer beside the webview Sink: latest frame, change counter, status/source strings matching the source set (starting, connecting, 'connected, waiting for frames', streaming, 'stream ended', 'disconnected (<code>) - retrying'), hz, frames_total, age_s, stale (>3 s or not streaming), 50-event list newest first with per-process ids and frame-event de-dup, sample, sentinels (paths with /v/>1e30), context (C6), capabilities (B3). Grep all callers of the Sink path before changing it. Unit tests on the hub with synthetic frames. |
| D3 background stream behind the bridge switch | M | D2 | Stream and Game.log reader run while the bridge switch is on, with the Live telemetry screen closed; still only when telemetry itself is on and eligible. Frame rate for the hub per decision (10 Hz kept unless a consumer needs 20). Channel switch = restart stream and per-channel state in process. privacy.md sentence 'only while ... the screen is open' rewritten for the bridge case. Tests: start/stop lifecycle, no stream when either switch is off. |
| D4 read-only routes, masked | L | D1, D2, B2 | Routes: GET /events (unnamed snapshot events on change, 1 Hz heartbeat; OpenDeck reconnects after 5 s silence), /api/snapshot, /api/session (public view, has_server_address/has_session_ids always false, log_age_s from A5), /api/signals (classes and counts only), /api/history (bridge shape: decide in spec whether to add heart_rate/boost/vsi series or serve nulls), /api/actions (+dangerous 9, keybind null, ETag), /api/action-states (map verbatim, ETag), /api/control-states, /api/context, /api/ship, /api/ships, /api/shield-faces (only if the data file is ported; else 404). /api/session/private, /api/people, /api/missions*, /api/stats, pages: 404. Frame masking per decision 5: wallet balance field and player-name field removed/blanked before serialising; test asserts neither key carries a value in /api/snapshot or /events. People roster never served. Port test_server.py cases that still apply (snapshot never carries private fields, signals without ids, control-states, context, sentinels, ETag). JSON shapes byte-compatible with what the two consumers read (field list in the area map). |
| D5 bridge switch, status UI, Activity, docs | M | D4, D3 | Settings -> Experimental: 'Telemetry bridge' switch (default and persistence per decisions 2/6), port field, status row (listening / port in use / off), connected-stream count. Activity: start, stop, bind failure, each trigger request; never per GET or SSE tick; no shard, handle or address. Stop at RunEvent::Exit. Contract types, TS mock, samples. Docs: privacy.md bridge section (local processes can read frames; clients may forward them; passphrase-protected game data is re-served without a secret), network table row (listening socket, loopback), user-guide section, truth note mirroring api-spec.md section 8 for the routes codex serves, with the 'not served' list. |
| D6 consumer smoke on side port + 8765 handover | S | D5 | Run codex bridge in mock mode on a side port (e.g. 8766); point sctelemetry-opendeck (smoke-bridge.js, smoke-context.js: asserts no POST) and the Edge Dash plugin at it via their base-URL setting. Checklist: Edge Dash accepts stream (200 + content-type), OpenDeck keys show states, PI connection test passes, 404 routes handled. Then handover per decision 3: stop the Python service unit, codex takes 8765. Record result in the spec. No change to either consumer repo expected; if one is needed, list it, do not patch here. |
| D7 POST /api/trigger behind the gate | M | D6, B7 | Only if decision 4 says in scope. Own off-by-default switch 'Allow key presses from the bridge' on top of the existing triggers switch. HTTP ladder: guard 403, content-type 415, size 413, JSON 400, name/hold 400, dangerous without pre-approval 409 CONFIRM_REQUIRED, in-flight lock per action across clients 429, debounce 429, transport 502, else 200 {status: TRIGGER_GAME_ACTION_STATUS_<NAME>, message}. Everything goes through TriggerGate; map Refusal -> source strings (NotListed -> UNKNOWN_ACTION at 200, HoldNotAllowed -> HOLD_NOT_ALLOWED at 200, Disabled -> FORBIDDEN 403). `confirm: true` from a client is honoured only for dangerous actions the user pre-approved in Settings (per-action allowlist); otherwise always 409. Gate change: debounce counted from reply + in-flight lock (grep all callers of the gate first; webview path must keep its first-press confirm). Activity line per request, refusals included. Mock/replay never reach the game. Tests: full ladder, gate-off refuses, pre-approval, port of 'dangerous actions need confirm'. privacy.md 'only when you press a button' sentence updated. |
| D8 alerts over the bridge, read-only | S | D4, C3 | GET /api/alerts {recent, active, rules summary, boot} with adapter (id sequence + boot id, t in unix seconds, supersedes). Named SSE `alert` events kind 'toast' only, exactly as today (OpenDeck treats any data block as a snapshot for a tick; add no other named event). Nothing while Notifications is Off. No PUT rules, no test/mute/audio/audio-client endpoints (404). Tests: port the applicable cases of test_alerts_api.py. |
| M1 contract model: abandon cooldown + time limit | S | S1, S0 | Add abandonedCooldownTime and timeToComplete to model Contract; extraction in starorg-gamedata domains/missions.rs, starorg-data gamedata/missions.rs, golden fixture regenerated. No UI change required; MISSION DETAILS may show the time limit. Touches files with in-flight edits: must follow S1. |
| M2 mission line parser | M | A5, S0 | New gamelog/missions.rs, substring/between only: Contract Accepted / Shared / New Objective toasts, CreateMarker (contract debug name minus trailing _N), CommsNotifications, EndMission, MissionEnded, ObjectiveUpserted, inventory request ok/fail, Join Match. Mission uuid never leaves the module: rows keyed by a short one-way hash. NOT the telemetry-address line. node_id only if decision 15 allows the fingerprint. Tests: 'no player captured', title markup and contract name, each line kind, on synthetic lines with fake ids. |
| M3 missions fold (memory only) | L | M2, M1 | MissionsState on the A5 hook: active contracts, shared detection (120 s), run rows with 5 results, withdrawn -> expired refinement, leave PU/menu/disconnect drops open contracts, shard move keeps them, stale backstop (12 h or limit + 300 s), counters. New off-by-default switch [experimental] telemetry_missions. Expiry from M1 time limit. View type + Tauri command + TS types + mock. Tests: active -> run -> payload, shared has no cooldown, log restart clears active not history, leaving PU vs shard move, new connection = new session. |
| M4 run history store | M | M3 | Capped JSON under <data>/telemetry/missions/ in the stints.rs Store style: format version, tmp+rename, row/byte cap, bad-file set-aside, Clear with a watermark that stays cleared. Storage row in starorg-core storage.rs, privacy.md row. Stores payout only if decision 15 allows. Tests: idempotent, later line per key wins, Clear survives replay. |
| M5 live cooldown timers | M | M4 | Per last own run: due/latest, abandon bounds, once_only hidden, running contract hidden, basis (gamedata / config / observed / none); observed gap needs >= 3 samples; packaged 2-entry override file + user override layer in config. Lower-bound formula per decision 15 (recommended: show firm latest bound, earliest labelled as estimate). In-process join to GameData (no subprocess). Tests: gamedata cooldowns, layer merge, observed needs samples. |
| M6 tracked-contract overlay + rewards join | M | M3 | Read actor.state.tracked_contract from the raw frame: three-valued tracked, synthesised row, objectives and ends_at override; match by title (id match stays marked unverified). In-process rewards/details join (owned blueprints, reputation, crime stat) replacing codex.py annotate. Tests: overlay incl. three-valued, rewards join (from test_codex.py cases). |
| M7 wallet deltas + payouts | M | M4 | Only if decision 15 allows. Memory-only by default: income/spent sums, downsampled net series, payout attribution (-5 s / +120 s, latest unpaid non-shared run, once per run), balance <= 0 ignored. The balance itself is never stored, served, logged or shown. Persisting sums/payouts needs its own switch + Storage + privacy rows. Amounts never enter LogEvent details, Activity or diagnostics. Tests: jump goes to latest run, survives sample pauses, ignores zero, downsample, no balance in any serialized view. |
| M8 missions UI + server health + stats | L | M5, M6, D4 | Missions panel (active, cooldowns, earnings if M7), mock state. Health score from verified inputs only (inventory-fail %, hub link, unexpected disconnects); game.debug terms left out until seen in a real frame. Stats view computed from capped JSON (stints + runs), no SQLite; Arena Commander sessions and seat time as follow-ups listed in the spec, not in this step. Missions backfill over logbackups honours the Clear watermark and the 128 MiB cut rule. Optional bridge route /api/missions serving only server.health for the OpenDeck key. Truth notes + changelog. |
| Z1 closeout | S | D6, C7, B6 | Specs status: done where finished; live-telemetry.md 'Still open' pruned; docs/changelog.md; Home.md/README.md. In sc-telemetry (user does it, repo is read-only for agents here): README note saying which parts now live in codex and what remains (schema generator + api-reference, web dashboard, OS audio sinks, hub fetch, org lookup, headless service). Board states synced. |

## Build notes

- D4 (app/src-tauri/src/bridge.rs): `/api/history` serves all eight series (speed, g, heart_rate, shield, boost, vsi, hydrogen, hull) from the bridge's own 4 Hz sampler over the hub, 180 s, so no series is null by design. `/api/signals` serves zone, armistice, jurisdiction, nearby classes with counts and times, and the own ship class; no game-data `info`. `/api/ship` and `/api/ships` carry `capabilities` as `{class, caps}` and `gamedata: null`. Event `detail` text is served as the source does (it may name the shard, like the public session).
- Masking: `actor.state.uec_balance` and `actor.state.player_name` are removed from every served frame; `people` is always `null`. `/api/shield-faces` is not served (data file not ported).
- The server listens only while Live telemetry and `[bridge] enabled` are both on and a channel carries the telemetry line; it stops with either switch and at quit.
- D8: `/api/alerts` returns `{recent, active, rules, boot, notifications}`; each alert is `{id, rule, severity, text, speech, sound, t, value, test, boot, supersedes}`. Alerts also join the event list as `ALERT`, as in the source. While Notifications is Off, `recent` and `active` are empty and no `alert` event is sent.
- D5: Settings -> Experimental -> Telemetry bridge (`BridgeSection.svelte`, shown always, under Live telemetry and Relay): switch (off by default, saved in `[bridge]`), port field (1024-65535, refused when equal to Live telemetry's port), status row (Off / Waiting for telemetry / Listening / Port in use / Not started), stream count while listening, the "any program on this PC can read it" warning. Commands `telemetry_bridge_status` (polled every 2 s while shown) and `telemetry_bridge_configure` (keeps `allow_triggers`). Activity: start, stop and a failed start only, a failed start once per reason (retries are silent); `BridgeHost::sync` returns the changes. The "Allow key presses from the bridge" switch is left for D7, marked by a comment under the bridge switch. Truth note: docs/telemetry-bridge.md.
- D7 (decision 4 as recommended): `POST /api/trigger` is served, refused unless `[bridge] allow_triggers` ("Allow key presses from the bridge", off by default) and "Allow game actions" are both on. Dangerous actions need the user's per-action approval in Settings (`[bridge] approved`, empty by default) plus the client's `"confirm": true`, else `409 CONFIRM_REQUIRED`. Ladder as the row above; the guard (`403`), media type (`415`) and size (`413`, 1024 bytes) run in `starorg-bridge` before the handler (`Router::post_json`), which reports them through `Router::on_refused` so they get their Activity line too. Gate change (`TriggerGate`): `check` puts the action in flight, `finish` releases it and starts the 1 s debounce from the reply; `TelemetryHost::trigger` (the only caller, shared by the webview and the bridge) always finishes. New refusal `in_flight` (`429` over HTTP). The webview's confirm is unchanged. Command `telemetry_bridge_triggers`; `TelemetryBridgeStatus` gained `triggers`, `game_actions_on`, `dangerous`. One Activity line per request (`Telemetry bridge: key press <action>: <STATUS> (<HTTP>)`, `?` for an invalid name). No D6 result (consumer smoke, 8765 handover) was recorded here when D7 was built.

## Decisions for the user

### 1. What stays in sc-telemetry?

Recommendation: Keep sc-telemetry alive as the research/headless tool, frozen for features once the codex bridge passes consumer smoke. Stays there: gRPC schema generator + api-reference.md, the three web dashboard pages, OS audio/TTS sinks and audio router, gamedata hub fetch, RSI org lookup, user-authored alert rule files, SQLite stats, headless service mode, non-loopback bind. Moves: resolver + map, ship caps, context, missing alert rules + event rules, Game.log gaps, read-only bridge, later missions.

Why: Those parts either need network, spawn processes, expose private fields, or need no app; each breaks a written codex promise. No deletion needed; two consumers keep a fallback.

### 2. Bridge on or off by default, and is the switch saved?

Recommendation: Off by default. Saved once the user turns it on (unlike MCP, which is off at every start). Works only while Live telemetry itself is on.

Why: Stream Deck keys are useless if the user must click a switch every launch; a saved listener is a new precedent, so it must be an explicit opt-in with a visible status row.

### 3. Who owns port 8765 during transition?

Recommendation: Python bridge keeps 8765 until D6 passes. Codex bridge is tested on a side port via each consumer's base-URL setting. Then the user stops the Python service unit and codex takes 8765 as its default. Codex never falls back to another port silently: 'port in use' is shown and the bridge stays off.

Why: Both consumers default to 127.0.0.1:8765 and cannot discover a port; a silent fallback would leave keys talking to the wrong bridge.

### 4. Is trigger over HTTP in scope?

Recommendation: Yes, but as the last bridge step (D7), behind its own off-by-default switch on top of the existing triggers switch. Dangerous actions over HTTP are refused (409) unless the user pre-approved that exact action in Settings; a client's `confirm: true` alone never counts as the user's answer.

Why: Hardware keys are the main reason for the bridge, but codex promises a press happens only when the user presses and that dangerous actions ask every time. Per-action pre-approval is the only way to keep both.

### 5. Privacy defaults for the bridge frame

Recommendation: Mask the wallet balance field and the player-name field in every served frame, always, no switch. People roster, /api/session/private, org lookup: not served (404). Session public view only.

Why: Source serves the frame unmasked to any local process. Masking keeps 'handles stay in memory'. Correction (review of D4-D8): the OpenDeck plugin's BALANCE key does read `actor.state.uec_balance` and shows N/A against the codex bridge; Edge Dash reads neither field. The rest of the frame, including the tracked mission's text, the ship and seat names (which can end in an entity id) and the shard ids, is served as the game sends it; the bridge docs and privacy.md say so. Whether to mask more is open for the user.

### 6. Auth model for the bridge

Recommendation: No bearer token on read routes (consumers cannot send one); exact Host + Origin guard, loopback bind only. State in privacy.md that passphrase-protected game data is re-served to local processes without a secret while the bridge is on.

Why: A token would break both consumers unchanged. The Host check is what stops DNS rebinding; the trade-off must be written down, not hidden.

### 7. May the game stream run with the Live telemetry screen closed?

Recommendation: Yes, only while the bridge switch is on (and later the missions switch). Rewrite the privacy.md sentence accordingly.

Why: Keys and mission history need frames when the screen is closed; today's promise says the opposite.

### 8. Resolver location and JS byte parity

Recommendation: Resolve in Rust (starorg-telemetry), one copy for app and bridge. Drop the JS-number emulation layer; commit golden vectors generated once from actionstate.js and pin the known number-format cases as tests.

Why: Parity exists only to match the plugin's fallback resolver; a committed fixture gives the same guarantee without tests depending on node or a sibling checkout.

### 9. Show unverified map groups?

Recommendation: Ship all 35 groups, with the `?` marker and tooltip on the 20 unverified ones. Update the spec line that says only verified groups are shown.

Why: Filtering hides most of the value; the marker keeps the honesty the spec wanted. Only the v_lights link is confirmed live.

### 10. Capability gating: label or disable?

Recommendation: Label only (NO MINING, muted); button stays pressable. Change the spec wording 'grey out'.

Why: Game data can be stale or the loadout modified; source behaviour is label only.

### 11. Which alert rule values win (quantum_low, radiation, health_low supersedes)?

Recommendation: Source values: quantum_low 0.2 / rearm 0.25, radiation >= 0.3 / rearm 0.2 with radiation_critical added, health_low supersedes health_half.

Why: Codex file is an older snapshot; source tests pin the newer values (trace radiation no longer fires).

### 12. User-authored alert rules and PUT /api/alerts/rules?

Recommendation: No. Keep codex's four per-rule overrides in config.toml. Mutating alert endpoints not served.

Why: An outside client rewriting the user's rules bypasses Settings; validator + merge/diff port is large for little gain.

### 13. Bridge-side audio (OS players, TTS processes, audio router)?

Recommendation: Not ported. Audio stays in the webview; bridge alert events are toast-only.

Why: Spawning OS processes and shipping WAVs contradicts the current delivery design; no consumer needs play jobs.

### 14. Alerts on replay, and cooldowns across a new stream?

Recommendation: Keep codex: a replay never fires alerts. Change reset on a new stream to keep cooldowns (source rebaseline behaviour) only if duplicate alerts after reconnect are seen.

Why: Replay alerts would confuse; cooldown loss on reconnect is minor.

### 15. Missions and stats: port at all, and with what stored data?

Recommendation: Port after the bridge, as its own off-by-default switch. Run history in capped JSON with Clear; no SQLite. Wallet deltas memory-only by default, persisted sums/payouts only behind a second switch; balance never. No shard-instance fingerprint, no per-row disconnect code/reason text. Cooldowns: show the firm latest bound; earliest shown as estimate until the lower-bound conflict (source says sooner than base sum, codex docs say never sooner) is settled by observation.

Why: Largest area (L), touches storage, privacy text and a factual disagreement between the two repos; each stored item needs its own privacy row.

### 16. Headless bridge (no app running)?

Recommendation: No. Bridge lives only in the Tauri app. If headless is needed later, a separate third binary, never a starorg-cli command.

Why: CI forbids hyper/tonic in the CLI tree and docs say the CLI never connects to the game.

### 17. Own-ship rule when telemetry and Game.log disagree

Recommendation: Adopt the source rule: telemetry vehicle and seat release, newest wins, ties to telemetry; quantum-target lines only a hint when the class matches.

Why: Codex marks any selected-quantum-target entity as yours, which miscounts nearby ships when the line belongs to another class.

### 18. Regex dependency for event-rule detail matching

Recommendation: No regex crate. Match on EventKind plus typed fields.

Why: Telemetry crate parses by substring today; source detail strings differ from codex texts anyway.

### 19. Keybind labels on /api/actions

Recommendation: Defer; serve keybind: null. Edge Dash falls back to its own label.

Why: Needs keybinds.py plus a dataset codex does not have; not a break.

### 20. Frame rate served to bridge clients

Recommendation: Keep 10 Hz with a 1 Hz heartbeat; raise only if a consumer shows a need.

Why: Consumers need the heartbeat, not 20 Hz; avoids touching the throttle and alert eval rate.

## Risks

- Plan rests on the supplied area maps; no file in either repo was re-read for this step. Line counts, rule counts and field lists should be re-checked by each step's worker before editing.
- Dirty working tree on feat/mission-rewards-details overlaps port targets (telemetry.rs host, contract types/schema/samples, starorg-core telemetry.rs, gamedata missions.rs, golden fixture). Starting port steps before that lands will cause conflicts (S1).
- Frame events (events.events[].type) are unverified on the current game build. Without them the context fast path and role-memo clearing cannot work; C6 ships hold-only.
- Only one action-to-field link (v_lights) is confirmed live; 20 of 35 groups are unverified. Wrong states will be shown with only a `?` marker as defence.
- game.debug inputs (ping, loss, server fps) and contract_id == mission id are unverified in the source; rules and health terms built on them may never fire or be wrong.
- Unauthenticated loopback listener is new for codex. Any local process can read masked frames and, with D7 on, press pre-approved actions. A missed Host check would allow DNS-rebinding reads.
- Frame masking must cover every serialisation path (/api/snapshot, /events, any recording served). A missed path leaks the user's handle or balance field to local processes. Needs a test per route.
- Consumer compatibility is by shape, not by shared tests: Edge Dash requires 200 + text/event-stream; OpenDeck reconnects after 5 s silence and treats named events as snapshots. A shape drift breaks keys silently; D6 smoke is manual.
- Four written promises change wording (stream only while screen open, press only when you press a button, shown then dropped, nothing leaves this PC). If docs lag code, the app contradicts its own privacy page.
- CLI/MCP promise: a stray dependency edge (starorg-core -> telemetry, or mcp -> bridge) pulls tonic/hyper into the CLI tree. CI guard must be extended in D1 before bridge code lands.
- B3 placed in starorg-core is linked by the CLI; it must stay a pure function with no new dependency.
- std::net thread-per-stream SSE server is hand-written HTTP. Slow or stuck clients need write timeouts and a connection cap or threads leak.
- Changing own-ship rule (A4) and `pu` naming (A2) can change nearby counts and stint 'systems' values for existing history.json rows; log_started identity must not change.
- TriggerGate debounce/in-flight change in D7 also affects the webview press path; callers must be grepped and the first-press confirm kept.
- Cooldown lower bound: the two repos assert opposite facts. A timer that says 'available' too early is a visible wrong answer.
- Missions with the screen closed depend on the background stream (D3); without it runs and payouts are missed and history has holes.
- New alert rules raise the count from 19 to 46; the per-rule override list in Settings and config.toml keys grow accordingly, and default-off Notifications means none of this is seen until the user opts in.
- Effort: tracks D and M are each L. Read-only bridge core (D1-D6) is M on its own only if missions, keybinds, people and alert mutation routes stay out as planned.
