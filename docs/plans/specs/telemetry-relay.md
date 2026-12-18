---
title: "Telemetry relay: share chosen live data with a team's own relay"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-18
---

# Telemetry relay: share chosen live data with a team's own relay

Draft, 2026-12-18. Nothing is built. Asked for by the owner: a way to give the app a relay
address so a team that hosts its own relay can see each other, with a choice of what is sent
and nothing chosen by default.

## What exists today

- **In the app**: the Live telemetry screen (`app/src/components/screens/TelemetryScreen.svelte`,
  [spec](live-telemetry.md)) shows the player's own data. It is the only UI; there is no web
  page and no browser view. Its rule is "loopback only, nothing leaves the computer".
- **sc-telemetry** (Python, `~/git/sc-telemetry`): the same data as a local web page on
  `127.0.0.1:8765`. It has **no** relay publisher and sends nothing off the PC (checked
  with its session, 2026-12-18); its recordings are what the relay's test publisher
  replays.
- **sc-tel-relay** (Rust, `~/git/sc-tel-relay`, one instance at `relay.starorg.tools`): a
  WebSocket relay with its own web UI for a group. Rooms with a password, ranks, Discord
  sign-in, RAM only, never reads inside `data`. Its `README.md` is the protocol
  description (version 2, `GET /ws`, JSON text frames, `hello` / `welcome` / `snap` /
  `state`, native-app login with a loopback redirect and a paste flow).

So the web UI for a team already exists: it is the relay's. There is no real publisher
anywhere yet: the only one is the relay's `scripts/fake_pub.py` (its "reference
publisher", replaying recordings). The app would be the first.

Read from the relay's `README.md` (2026-12-18):

- A publisher sends `{"op":"state","kind":"<kind>","data":{...}}`: latest value per
  member and kind, up to 16 kinds, removed on disconnect. The web UI understands the
  kinds `frame` (the game's telemetry frame), `signals` and `session` (both from
  `Game.log`). The relay never checks `data`; the shapes are conventions.
- Limits come in `welcome.limits`; more than 60 inbound messages a second are dropped
  silently; a socket is closed with 4401 when its token expires (refresh ahead of `exp`).
- Invites exist: whoever may `admit` sends `{"op":"invite","ttl","uses"}` and gets a code;
  a joiner sends it in `hello` in place of the password. The web UI's link form is
  `https://<relay>/#room=<name>&invite=<code>` (in the fragment, never sent to a server).
- "Publishers decide what leaves the PC": the test publisher strips `uec_balance`.
- The relay's operator can read every room; everyone in a room sees each other's Discord
  user id.

## Proposal

The app becomes one more publisher for sc-tel-relay's protocol. No new protocol and no
relay code in this repository.

- **Its own switch, off.** `[experimental] telemetry_relay`, under Live telemetry in
  Settings, counted only while telemetry is on. No preset or other switch turns it on.
- **No default address.** The relay URL field is empty. Nothing is contacted until the
  user types one. `wss://` only; `ws://` is refused except for `localhost` (the relay's
  tokens are bearer credentials).
- **Nothing sent by default.** A list of data groups, every one off. A frame is built from
  the groups that are on; with none on, the app connects to nothing. Proposed groups, each
  with the exact fields listed next to its switch:
  - ship: class, hull, fuel, shields
  - pilot: health, oxygen, vitals
  - flight: speed, G, master mode, gear
  - location: system and place ids (needs Game.log on)
  - crime: CrimeStat
  - contract: tracked contract name (once the app reads it)
- **Never sent, no switch for it**: other players' handles (People, and the handles the
  `signals` kind carries), wallet balance, entity ids, server address, shard and session
  ids, the raw frame, and anything from `TriggerGameAction` (list after sc-telemetry's
  own masking, `scripts/gen_api_spec.py` `SENSITIVE`). The relay's
  per-reporter sightings (`"own":true`) are out of scope.
- **Send only.** First version publishes (`role:"pub"`, no `recv`). Seeing the team is the
  relay's web UI, opened in the system browser by a button. A team panel inside the app is
  a later step.
- **Sign-in** (decided 2026-12-18): Discord sign-in through the relay's native flow
  (`/auth/login?port=&state=&challenge=`, then `/auth/exchange`) in the system browser,
  with pasting a client token as the fallback. Never a token inside a link. The sign-in
  step says that others in the room see the Discord user id and server nickname. The token is kept in the OS
  keyring, never in `config.toml`, and is cleared by "Sign out" and by turning the switch
  off.
- **Room**: name and password typed by the user; the password is kept with the token.
- **Seen before it is sent**: the settings section shows the next frame as it would go
  out, and a counter of frames sent this session.
- **Transport**: `starorg-net` (the app's only network crate), which gains a WebSocket
  client. The CLI and the MCP server never link it and never connect.

## Join link from the org bot (later)

Decided 2026-12-18: for event sessions the org bot hands out an invite and stays out of
the data path. It posts a link that opens the app (a custom URL scheme, name not settled),
carrying the relay address, room and invite code. The app has no URL scheme and no
single-instance handling today (`app/src-tauri`: no deep-link or single-instance plugin),
so this needs both, plus the scheme in the Linux `.desktop` file
(`x-scheme-handler/...`), the Windows installer and the MSIX manifest. What a link may do
by itself: **prefill only, with a confirmation** (decided 2026-12-18). The link opens the
relay settings with address, room and invite filled in and a dialog naming the host and
what would be sent; the user clicks Join. A link never turns telemetry or sharing on and
never selects a data group.

## Data contract (from the relay's session, 2026-12-18)

Read from `sc-tel-relay` `src/index.html` (`renderCard`) by the session working there; the
relay never parses `data`, and every read in its web UI is optional, so partial frames
draw.

- Kind `frame`: `vehicle.state.{class_name, health, shields.level, power.shield_generators,
  power.powerplants}`, `vehicle.state.flight.instruments.{hydrogen_fuel, quantum_fuel,
  speed, boost.reserves, boost.engaged}`, `vehicle.state.master_mode.mode`,
  `vehicle.state.flight.state.{is_landed, gear}`, `actor.vitals.{health, oxygen}.{current,
  max}`, `actor.vitals.heart_rate`, `actor.state.{crew_role, operator_mode}`,
  `actor.environment.breathable_atmosphere`.
- Kind `signals`: `own_ship.display`, `zone.text`, `armistice` (nothing else; never other
  players' handles). Kind `session`: `system`, `shard_short`.
- So the groups map as: ship and flight = `frame.vehicle.state`, pilot = `frame.actor`,
  location = `signals.zone.text` + `session.system`. The web UI reads nothing for crime
  or contract yet: not sent until it does.
- Marker (agreed 2026-12-18): the frame's `data` carries `"shared": [...]` at the top
  level with the groups that are on (`ship`, `pilot`, `flight`, `location`, `crime`,
  `contract`). A frame with no `vehicle` and a `shared` without `ship` draws as "Ship not
  shared"; without `shared` it draws as "On foot" as before. Flight fields live under
  `vehicle.state`, so flight on with ship off still sends a `vehicle` object and the card
  shows a ship with empty bars: decide whether flight needs ship.
- Limits: 65,536 bytes a message, 60 messages a second, 16 kinds. A send-only socket
  silent for 70 s is dropped, and a card goes stale by the age of its newest frame: send
  a frame at least every few seconds. Close code 1008 "replaced by a newer connection":
  never reconnect by itself on 1008.
- Invites have no HTTP API (only the WebSocket `invite` op), so an org bot must hold a
  `view` socket and receives room traffic. That conflicts with "bot out of the data
  path" until the relay gains an HTTP invite endpoint or a control-only role.
- Link forms agreed with the relay side; scheme `starorg-codex://` (decided 2026-12-18): the shareable link stays
  `https://<relay>/#room=<room>&invite=<code>` (Discord does not make custom schemes
  clickable) and its page offers "Open in Star Org Codex", which uses
  `starorg-codex://relay/join?v=1&relay=<https origin>&room=<room>&invite=<32 hex>`. The app
  refuses a `relay` that is not an https origin (localhost excepted) or that carries
  userinfo, a path, a query or a fragment.

## Link handler platforms (2026-12-18)

The user wants the `starorg-codex://` link working on Windows in the first version, not
only Linux (relayed by the relay's session; unverified notes from it, check against the
current Tauri docs before building): the deep-link plugin with the scheme in
`tauri.conf.json`; registration at startup for dev and portable runs; the single-instance
plugin so a link reaches the window that is already open (on Windows and Linux the link
arrives as an argument of a new process); the Store (MSIX) build needs its own protocol
entry in the package manifest, and whether a hyphen is allowed in the scheme name there
must be checked before anything ships, because the relay already emits this name.

## What this changes elsewhere

- [privacy.md](../../privacy.md): "nothing leaves this PC" stays true for Live telemetry
  itself; the relay gets its own section and a row in the network table (who is contacted:
  the address the user typed; what is sent: the groups switched on).
- [live-telemetry.md](live-telemetry.md): the stream must run without the screen open for
  publishing to be useful ("a stream that keeps running in the background" is already on
  its open list).
- `THIRD_PARTY_NOTICES.md` and `deny.toml` for the WebSocket and keyring dependencies.
- The Microsoft Store listing's data statement.

## Open questions

1. A written protocol document. sc-tel-relay's `README.md` is the only description. A
   versioned `docs/protocol.md` in that repository (ops, limits, close codes, the shape of
   a member frame's `data`) would let both publishers and third-party relays agree. Who
   owns the shape of `data`: today sc-telemetry's publisher decides it.
2. Should the field names inside `data` match sc-telemetry's, so the relay's web UI draws
   both publishers alike? (Assumed yes.)
3. Rate: sc-telemetry's publish rate and the relay's `limits` in `welcome`; assumed at most
   1 frame a second, less when nothing changed.
4. May the app create a room (`"create":true`), or only join?
5. Relays without Discord (minted tokens): is a pasted token enough?
6. ~~Is `relay.starorg.tools` offered as a suggestion?~~ Decided 2026-12-18: the field is
   empty, no suggested host. Later the main org bot may run sessions for events that
   share telemetry (not designed).
7. Windows Store build: is an outbound connection to a user-typed host acceptable under
   the current listing?
