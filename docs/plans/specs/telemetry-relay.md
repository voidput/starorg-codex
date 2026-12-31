---
title: "Telemetry relay: share chosen live data with a team's own relay"
tags: [docs, plans, specs]
status: active
updated: 2026-12-30
---

# Telemetry relay: share chosen live data with a team's own relay

**2026-12-25 (owner): this describes 2.0 to 2.2.** In 2.3 the relay is no built-in plugin. It
moves to its own repository and runs in the [plugin sandbox](plugin-sandbox.md); what stays in
the app and what moves is in [relay plugin](relay-plugin.md). Sharing does not carry over the
update: it is off until the plugin is installed and Start sharing is answered again.

**In every shipped build since 2.0 (owner decision, 2026-12-23).** The app crate's `relay` cargo
feature (`crate::relay::RELAY_AVAILABLE`) is in `default`, like `lan` and `overlay`; it was left
out of the 1.x releases from 2026-12-19 while the stop and sign-out races were open. It stays
off until the user sets it up and starts it. `--no-default-features` is the build without it: the
host starts nothing, makes no relay or sign-in request, never opens the keyring for the relay,
ignores join links, `relay_status` says `available: false` and the Plugins list says "Not in this
version". CI builds and tests both ways.

Active, 2026-12-18. Built so far: the publisher core (`crates/starorg-relay`) and the app's
backend host and contract, the `starorg-codex://` link handler, the drawer, the setup wizard and
the built-in plugin (see "Build status" and "As a plugin" below). Originally drafted 2026-12-18. Asked for by the owner: a way to give the app a relay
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
  - shard (added 2026-12-30): shard, region, joined when, ping, packet loss, server fps. On the
    same day flight got the quantum jump, and location its destination (sent with flight only)
- **Never sent, no switch for it**: other players' handles (People, and the handles the
  `signals` kind carries), wallet balance, entity ids, server address, session
  ids, the raw frame, and anything from `TriggerGameAction` (list after sc-telemetry's
  own masking, `scripts/gen_api_spec.py` `SENSITIVE`). The relay's
  per-reporter sightings (`"own":true`) are out of scope.
- **Send only.** First version publishes (`role:"pub"`, no `recv`). Seeing the team is the
  relay's web UI, opened in the system browser by a button. The team inside the app is 2.2:
  [party and fleet view](relay-party-fleet.md). It needs no relay change (`recv:true` on the
  publishing socket, or `role:"view"`), has its own switch, off, and adds one field to the
  pilot group (the life state: downed, down or dead, and its age).
- **Sign-in** (decided 2026-12-18): Discord sign-in through the relay's native flow
  (`/auth/login?port=&state=&challenge=`, then `/auth/exchange`) in the system browser,
  with pasting a client token as the fallback. Never a token inside a link. The sign-in
  step says that others in the room see the Discord user id and server nickname. The token is kept in the OS
  keyring, never in `config.toml`, and is cleared by "Sign out" only (changed 2026-12-18: stopping sharing
  keeps it, because sharing is started and stopped often).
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
  location = `signals.zone.text` + `session.system`, shard = `session.{shard, shard_short,
  region_name, joined_at}` + `frame.game.debug`. The web UI reads nothing for crime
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

## Build status (backend host and contract, 2026-12-18)

- Settings in `config.toml` `[relay]` (`enabled`, `address`, `room`, `member_name`,
  `[relay.groups]`), not `[experimental] telemetry_relay`: an absent section is all off, only
  true and non-empty keys are written, no secret ever. `[relay]` changes only through
  `starorg_core::config::update_relay_prefs` (read, change, write under the config lock);
  `Config::save` keeps the `[relay]` on disk, so a stale copy saved by another settings
  command never turns sharing back on.
- The token and the room door (password or invite) in the keyring (`crate::tokens`
  `Slot::RelayToken`, `Slot::RelayDoor`), each a JSON record bound to the relay origin (and
  room). Stopping sharing keeps the token and the door; Sign out deletes the token (a renewal
  or sign-in exchange in flight is kept only if the token slot did not change meanwhile). A
  keyring that refuses or does not answer the delete (a locked item whose unlock prompt was
  dismissed, a Secret Service daemon that is there but fails) makes Sign out report that the
  token could not be removed instead of a clean sign-out; only `Ok`, `NoEntry`, a read proving
  `NoEntry`, or a system with no keyring service at all (`tokens::Keyring::absent`: the bus
  answers `ServiceUnknown` for the Secret Service, or there is no session bus) count as gone,
  and the fallback file is deleted whatever the keyring answers. Sign out first writes a
  signed-out mark per relay origin (`RelayDeps::signed_out`, `relay-signed-out.json` in the
  data folder, origins only), before the delete: the relay in Settings, and the kept token's
  relay when it is positively known; whenever it is not (`RelayHost::forget_token`: the token
  was never read, read as nothing, is not a record, or was read from or written to the
  fallback file, which `KeyringOrFile::get` answers with when the keyring is empty or does not
  answer while the keyring may still hold a token for another relay), `*`, every let-in
  dropped (changed 2026-12-19). While a mark is set a token for that relay found in the
  keyring is ignored and its delete is tried again at each keyring read (Retry, the next start; never at each
  status poll), and only when the marks were read: marks that cannot be read ignore the token
  and leave it. Only a new sign-in or pasted token clears it, for its own relay only, a renewal
  never: a `*` mark (also what marks that cannot be read count as) stays, with that relay let
  out of it (`!origin`), so every other relay stays signed out. A mark that cannot be saved
  in the data folder goes to a second copy beside the token files (`SignedOutFile::backup`,
  config folder; sign-outs only, never a let-in; read with the first, a mark for every relay
  there dropping every let-in; removed by the next save of the first, so a sign-in needs the
  first written; unreadable counts as every relay signed out; changed 2026-12-19). A mark that
  cannot be saved in either: Sign out is never reported as done, also when the token is gone
  as far as the session can tell (a keyring it cannot reach, another session's or one counted
  absent without a session bus, may still hold it; changed 2026-12-19); when the keyring keeps
  it, Sign out says the sign-in may be used again after a restart and to remove it by hand.
  Its errors name the places that kept the token (`tokens::DeleteError::kept_in`, a typed
  `tokens::KeptIn`: the keyring, the app folder or both, never read back from the error text;
  `delete_everywhere` reports every failed place).
  Sharing stops either way (changed 2026-12-19). The UI says "signed out, but the sign-in may
  still be on this computer" for such an answer, and while `sign_in.checking` is set it shows the
  sign-in and the door as being checked, never as missing.
- `app/src-tauri/src/relay.rs` `RelayHost`: starts the publisher only when Live telemetry is
  on, a live game stream is connected, the switch is on, the address is valid, a room and its
  door are kept, a token for that relay is kept and a sending group is on. The room door was
  added as a condition: the relay refuses every hello without a password or invite. A lost link
  keeps sharing for 15 s; a stopped stream, a replay or the mock stops it at once (the mock and
  replays never reach the host). One renewal on `needs_sign_in` or 5 min before expiry.
  The watcher thread is started before the publisher (`apply_locked`, which consumes its epoch
  as soon as it starts); when it cannot start, no publisher is made at all (no connection is
  tried, nothing is logged as shared), the status is off with a warning, and sharing is tried
  again at the next change, Retry included (changed 2026-12-19). Every stream feed carries its telemetry session; anything of a session already ended is
  dropped under the host's lock. Shutdown at app exit is terminal, and a publisher stopped
  while connecting never sends its hello: dropping the publisher closes its hello gate and
  waits (at most 2 s) for a hello already on its way; one still stuck in its send then is cut
  off (the task is aborted, never polled again), so once the drop returns no hello is still to
  go out (changed 2026-12-19). A pasted token or a browser sign-in of another account stops a
  running publisher before its keyring write, and unless a publisher runs as the same account
  it holds every start until the write is done (a reconcile in flight starts none as the old
  account meanwhile), and the Live telemetry switch is read back from
  `config.toml` one caller at a time (`RelayHost::sync_telemetry_on`), so racing telemetry
  configures never leave the host on with the switch saved off (changed 2026-12-19). Each write of `config.toml` or the relay keyring
  entries runs with its reconcile as one step under the host's reconciling lock (a reconcile in
  flight never acts on a token or switch it read before the write). Stop sharing, Sign out, a
  save with no group or without the door, and Live telemetry off drop the publisher at once,
  before they wait for a reconcile in flight (which may sit in a keyring unlock prompt). So do
  the changes of where or what is shared (changed 2026-12-19): a save that changes the address,
  the room, the name in the room or the room password, or turns a group off, and a join link
  accepted while sharing is on (it replaces the door, and may turn sharing off); the publisher
  never keeps sending under the old values while the prompt is open, and the change's own
  reconcile starts it again on the new ones. The end of the link's grace time is a stop under
  the state lock in the watcher, never queued behind a reconcile. The status poll does not wait
  for a keyring read in flight either: it reports `sign_in.checking` (the sign-in and door
  unknown for now) instead. A command's own answer (save, sign-in, pasted token, join link,
  Sign out, Retry) waits for the secrets and is never `checking` (changed 2026-12-19). The end
  of the link's grace time stops before a token renewal runs, and a renewal runs on its own
  thread (`starorg-relay-renew`), so one that hangs up to the HTTP timeout never keeps the
  watcher from stopping the publisher when the grace time ends; what it brings back is kept
  only through the token compare-and-store. A renewal sends nothing once its publisher is gone
  (checked at the thread's start); one that outlives its publisher hands the new token to the
  publisher running on the old one (a settings change restarted it), and touches the sign-in
  state (its one try, the error) only then. Never two renewals at once.
- Contract: `relay_status`, `set_relay_settings`, `relay_sign_in`, `relay_cancel_sign_in`,
  `relay_paste_token`, `relay_sign_out`, `relay_retry`, `relay_parse_link`,
  `relay_accept_join`, event `relay` (`app/src-tauri/src/contract/relay.rs`,
  `app/src/lib/contract/relay.ts`).
- Not mapped from codex data: the short shard (the filter never sends it); crime and contract
  (the relay's page reads neither). The stream runs only while the Live telemetry screen is
  open, so sharing does too until a background stream exists.

## Build status (link handler, 2026-12-18)

- `tauri-plugin-single-instance` (feature `deep-link`, registered first) and
  `tauri-plugin-deep-link`, scheme `starorg-codex` in `tauri.conf.json`; Rust only, no webview
  permission. On Linux single-instance adds zbus 5 next to keyring's zbus 4 (same advisory IDs,
  already ignored in `deny.toml`); a dev build uses its own bus name.
- `app/src-tauri/src/deeplink.rs`: cold start (`get_current()` in `setup`), a second launch (the
  single-instance callback) and the plugin's open-url event. Only `[exe, link]` is a link; a link
  next to other arguments is refused, and the worker subcommands never see one. A link is
  checked with `parse_join_link` only and held as the pending join (latest wins, 10 minutes,
  cleared when fetched or dismissed); the window comes forward (also out of the tray) and the
  event `relay-link` tells the UI. Anything else: one Activity line with its length and reason.
  Second-instance processes exit before the app's background work starts.
- Contract: `relay_pending_link` (the link and its dialog view, cleared) and
  `relay_dismiss_link`; event `relay-link` (no payload).
- Registration: deb and rpm through the `.desktop` files (the bundler's menu entry and
  `linux/starorg-codex-app.desktop`), NSIS through the bundler, the Store package through
  `uap3:Protocol Name="starorg-codex" Parameters="&quot;%1&quot;"` in `app/scripts/msix.ts`
  (a hyphen is allowed by every schema version). Dev, AppImage and portable runs register at
  start-up, never over another handler, never from `/usr` or `/opt`, Flatpak, Snap or the
  Store build.
- Not tested on a real desktop here: Windows (compiled for `x86_64-pc-windows-gnu` only), the
  Store package's argument form, single-instance inside the MSIX container, and the handler
  on a real Linux desktop.

## Review fixes (app wiring, 2026-12-18)

- The UI now takes the link: `relay.startJoinLinks()` (App.svelte, once) fetches
  `relay_pending_link` on start (cold start: the event fired before the page loaded) and on
  each `relay-link`, and opens the confirm dialog (`watchJoinLinks` in `app/src/lib/relay.ts`).
- Accepting a link while sharing is on, for another relay or another room (also on the same
  relay), turns the switch off (`RelayJoinView.turns_sharing_off`; the dialog and the toast say
  so). Without that, a signed-in user would have been moved into the link's room at once.
- `relay_status` no longer opens the keyring on every once-a-second poll: `RelayHost` keeps the
  two relay entries as last read or written (every write goes through it); Retry reads again.
- The store drops a `relay_status` answer asked before a save finished (`StatusGate`), so an
  old poll can no longer put a group the user just turned off back on.
- The sign-in Activity line names the relay's host only, not the Discord name.
- docs/privacy.md lists the sign-in's own requests (login page, code exchange, renewal).

## Open links share the handler (2026-12-23)

The same scheme now carries a second, relay-independent link for the local MCP server's
answers ([user guide](../../user-guide.md#links-that-open-a-screen)):

```text
starorg-codex://open/<screen>[?q=<url-encoded text>]
screen = blueprints | mining | commodities | loot | wikelo | shops | missions
```

- `deeplink.rs` routes by host: `open` goes to `app/src-tauri/src/openlink.rs`, everything
  else to the join-link path above, unchanged. Same three arrival paths, same `[exe, link]`
  rule, same `MAX_LINK`.
- Strict parse (`parse_open_link`): scheme and host in any case, a known screen name (any
  case) and nothing after it, no port, userinfo or fragment; only `q`, at most once; `q`
  form-decoded, trimmed, at most 200 characters, no control or invisible format characters
  (the relay's `display_label` set). No `q` opens the screen only.
- It only navigates: no confirm dialog, no setting, nothing applied, launched or turned on.
  The window comes forward (`tray::show_main`), event `open-link` carries `{screen, q}`, and
  the link is held in its own `PendingOpen` (managed state, not the relay host; latest wins,
  10 minutes) for a cold start; the UI takes it with `open_pending_link` on mount and after
  each event (`watchOpenLinks` in `app/src/lib/openlink.ts`).
- Activity: "Link: opened <screen> ..." without the search text; refused links give their
  length and reason only.
- Because open links work without the relay, dev, AppImage and portable runs register the
  scheme at start-up in every build again (the release switch had turned that off); the other
  registration rules stay. Relay links in a build without the relay are still ignored.

## Ship list links share the handler (2026-12-30)

A fifth kind, agreed with RSI+ as its sender ([user guide](../../user-guide.md#a-ship-list-from-a-link),
[fleet import](starorg-codex-v1-addendum.md)):

```text
starorg-codex://fleet/import?ships=Arrow,2x%20Cutlass%20Black
```

- `deeplink.rs` routes host `fleet` to `app/src-tauri/src/fleetlink.rs`; same three arrival paths, same
  `[exe, link]` rule, same `MAX_LINK`, every build.
- The link is read as it was sent, from the command line, on a cold start (`first_links`) and a second
  instance (`on_second_instance`). The deep-link plugin's open-url event has only the URL parser's form,
  in which `/x/../import`, `fleet:/import` and `@fleet/import` look valid, so it passes a ship list link
  over (`command_line_only`): one arrival, handled once.
- `parse_fleet_link` checks that text: path exactly `/import`, exactly one key
  `ships`, no port, userinfo or fragment. Split on raw commas, then each entry percent-decoded once,
  strictly (`+` stays a plus). Caps: 200 entries, 100 characters each (`TEXT_LINE_MAX` of the
  importer). Refused after decoding: control, line break, bidirectional and invisible characters, and an
  entry that does not start with a letter or digit, so none can become a `#` comment or turn the list into
  a JSON file for the importer. Blank entries are dropped; none left is refused. A count outside 1 to
  999 is no count: that entry shows up under "Not matched".
- **Prefill only.** Any website can open the link. `PendingOpen<FleetLink>` holds the list (latest wins,
  10 minutes, cleared when fetched); the event `fleet-link` has no payload, since every window hears
  events, and only the main window may call `open_pending_fleet_link`. The UI (`app/src/lib/fleetlink.ts`)
  fills the import dialog's paste box; the check and the import stay the user's clicks.
- The user's work wins: typed text, a report or a running check or import stays, and the dialog offers
  the list. It waits behind another dialog, the setup wizard and a page without game data (which
  says so), in memory only. A waiting list goes after 10 minutes, when the user goes to another page and
  when they stay on one with unsaved changes; a message says so. The list in the box goes when the dialog
  closes, unless the user edited it.
- Activity: the number of entries, or length and reason. No log has a name or the link.
- Checks: `fleetlink_tests.rs`, `app/tests/fleetlink.test.ts`, `app/scripts/keyboard-fleet-link.cjs`.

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

## As a plugin (built 2026-12-23)

`tools.starorg.relay` (`app/src-tauri/src/plugins/relay/`) is a thin wrapper over
`crate::relay::RelayHost`, like the bridge's. What is sent did not change by one field.

- **Switch** (owner, 2026-12-24; before that it was Start / Stop sharing itself): `[relay] plugin`,
  "the relay is part of my app", off by default and for every 1.x file. `RelayHost::set_plugin` is
  the only writer besides an accepted join link. Off: `RelayHost::on` gates every connection,
  request, renewal, keyring and marks read, `relay_status` says `plugin: false`, the commands are
  refused, and the window shows `PluginOff` on the Sharing page and no relay part elsewhere. Turning
  it off stops sharing at once and keeps the address, room, door, token and groups; turning it on
  never starts sharing.
- **Start sharing** is the window's command (`set_relay_settings`), after a question naming the relay,
  the kinds of data and who reads them (`RelayStartDialog.svelte`, `relay.askStart`); with something
  missing the setup wizard opens there instead.
- **UI**: one self-contained component, `components/telemetry/RelayPanel.svelte` (the Sharing block
  always open, then the `PluginSection`s Relay and room, Sign-in, What is sent), plus the short
  controls in the plugin's row (`RelayPluginRow.svelte`).
- **State**: the host's `Running` is the publisher's `Connected`, or sharing not started. Every other
  state is `Waiting` with its own reason: `no_address`, `no_room`, `no_door`, `signed_out`,
  `no_groups`, `waiting_for_game`, `starting`, `connecting`, `in_lobby`, `sign_in_expired`,
  `error_replaced`, `error_refused`, `error_unreachable`. `Failed` is not used: it is sticky in the
  plugin host, and a relay that is back must not read as stopped. The texts are fixed; the relay's
  own words stay on the Sharing screen.
- **Follows the relay**: `RelayHost::set_on_change` nudges the plugin host (`Host::nudger`, which
  only queues) whenever the publisher, the settings or the sign-in change.
- **Keyring**: the row never opens it; `RelayHost::facts` answers from what was read before.
- **Address change**: saving another relay origin while sharing is on stops it and turns the switch
  off. Token, password and invite are kept per relay (the last two per room), so none is ever read
  for another address.
- **Consent**: the switch counts only with `[relay] consent = 2` (`RelayPrefs::sharing`), which only
  Start sharing in 2.x writes and every switch-off removes. `RelayHost::load_prefs` reads a switch
  without it as off, so nothing can start before `settle_update` turned it off at start (`was_on`
  keeps the question until the next change). Sign out switches sharing off as well.
- **Backoff**: only a connection that held for 60 s starts it over; renewed sign-ins the relay
  refuses again wait for it too. Every send ends after 10 s, and at once on a stop.
- **Left-on switch**: at start, `[relay] enabled` with neither a password or invite for that room
  nor a sign-in to that relay on this PC goes off (`RelayHost::settle_left_on`): it cannot be told
  that the user started sharing here. An unreadable keyring leaves it (nothing starts without the
  secrets).
- **Browser refusal**: a sign-in the user or Discord refuses comes back to the app as `error=...`
  and is said ("not allowed in the browser"); it used to end without a word.

What the relay's server must have for the sign-in: its own Discord application with the redirect
`https://<relay>/auth/callback` (the app has no Discord id or secret and is not registered
anywhere); `GET /auth/login?port=&state=&challenge=`, ending in a redirect to
`http://127.0.0.1:<port>/cb?code=&state=` (or `error=`) within 120 seconds; `POST /auth/exchange`
and `POST /auth/refresh`; a `client` token; close code 4401 when the token is no longer good.

## Relaunch and a closed game (built 2026-12-26)

Report: the relay joined the last room by itself when the app was started again. Cause:
`[relay] enabled = true` (with `consent = 2`) and `[relay] team = true` persist in `config.toml`;
at start `lib.rs` calls `sync_telemetry_on` and the game stream's `RelayFeed::Link(true)`
(`RelayHost::feed_at`) spawns `starorg-relay-start` → `reconcile`, which finds every condition
met and starts the publisher. A switch that stayed on was a standing order to join whenever the
game streamed, across launches.

**Nothing joins after a launch** (`relay/session.rs`, `RelayHost::settle_launch`, before the first
`reconcile`). With **When the app starts: Ask** (`[relay] on_start`, default ask; old files without
the key ask): if sharing or See my team is on, both are saved off and what was on goes to
`[relay] resume = ["share", "team"]` (crash-safe; Not now keeps it so the next launch asks again).
If that save fails, an in-memory mask (`masked`) keeps both off for the run. Then the question.

**What "still up" checks.** The relay protocol (sc-tel-relay `docs/protocol.md`) has no room-status
request: any `hello` with the right password joins (presence is visible; an approve room shows the
user as waiting), and a missing room and a wrong password both close with 1008 "wrong room or
password" (and count toward the per-IP lockout). So the app asks the least revealing thing:
`GET <relay>/healthz` (`starorg_relay::signin::answers`; no token, room, name or cookie; any answer
below 500 counts), plus whether a sign-in for that relay is kept (keyring only, nothing sent). The
UI says only "<host> answers. Whether the room is still open shows only once you join." A room
refused after Reconnect (`watch_refusal`, `Refused` with "wrong room") becomes `check: closed`:
"Room “…” has closed." with Dismiss (switches off, clears `resume`).

**The question** (`RelayStatus.ask`, event `relay-ask`, command `relay_answer`): `why` launch or
game_back; `check` checking / answers / unreachable / closed. Reconnect restores `resume` (same
groups, nothing else changed); Not now drops the question for this run; Try again checks again;
Dismiss after closed switches off. No timeout joins. On the Live telemetry page a non-modal notice
(`RelayAskNotice.svelte`), elsewhere a toast that stays (no focus taken). The game overlay's team
parts show their usual not-connected state meanwhile (the switches are off). **Reconnect by
myself** restores `resume` at launch without asking (the old behaviour).

**Leaving a closed game** (`LeaveClock`, monotonic `Instant`, driven by a `starorg-relay-leave`
thread every second; tests drive `leave_tick` with an injected clock). The clock starts on
`RelayFeed::Link(false)` / `Ended` (the existing game notion; no process scan), or on the click
that turned a switch on while the game was not live; the game back cancels it. After
`[relay] leave_after_min` (5..=15, default 10; 0 or `false` = Never; out of range clamped on read
and not written back) the app stops sharing and See my team as Stop sharing does (sign-in kept),
keeps `resume`, and says "Left the room: the game was closed for N minutes.". The game back then
asks (`why: game_back`), or restores by itself with Reconnect by myself. **Stay connected** holds
until the game next comes back. A link loss shorter than the clock reconnects as before (backoff
unchanged); a leave stops the publisher and its backoff with it.

Deep links and the CLI are unchanged: a join link only fills in after its dialog (a click), and
the CLI/MCP never link the relay crate.

### Room ids and "my rooms" (built 2026-12-26; relay side unreleased)

**The relay side is not released yet** (sc-tel-relay branch `feat/room-ids`, `docs/protocol.md`
"Rooms"): the shapes below may still change. All of them live in one module,
`crates/starorg-relay/src/rooms.rs` (cap name, hello field, close code 4409, `GET /rooms` body,
timeouts), so a change there is one edit. Everything is gated on the relay: an older relay sends no
`room_id` cap, ignores the hello field and answers `/rooms` with 404, and then the app behaves
exactly as above.

- **The id.** A relay with the `room_id` cap names the room's id (32 lowercase hex, made up by the
  relay, never derived from the name) in `welcome.room_id`. The app keeps it in `config.toml` as
  `[relay] room_id` beside `room` (not a secret), only when the welcome had the cap, and sends it
  as `hello.room_id` on the next join. Keeping it does not restart the connection (the running
  publisher's key takes the id). **It is dropped** when the user saves another relay address or
  another room name (`session_saved`), when a join link names another relay or room, when the user
  chooses the other room of that name ("Join the new room"), and on Dismiss of a room that is not
  listed. Sign out keeps it (it says nothing about the account).
- **The check at relaunch and at the game's return** (`check_ask`, the same two moments that ran
  `healthz` before; nothing else is sent without a click): signed in to that relay,
  `GET <relay>/rooms` with `Authorization: Bearer <token>` (the token only to the relay it was
  issued for, no redirect followed, 8 s timeout, 256 KB body limit). It joins nothing and shows the
  user to nobody. What comes back: the account's open rooms (`id`, `name`, `online`, `rank`, `host`,
  `managed`); the app uses the name, the id and `online` only and keeps none of it.
  - listed with the kept id, or no id kept yet (first run after the update) and listed by name:
    `check: open`, "Room “x” is open, N online. Reconnect?";
  - listed under the name with another id: `check: other_room`, "A different room uses the name
    “x” now." Reconnect is labelled "Join the new room", is not the main button, and drops the
    kept id (the user joins by name alone);
  - not listed: `check: not_listed`, "Room “x” is closed, or you are no longer in it." with Dismiss
    only; nothing is tried;
  - 404: an older relay, `healthz` as before, today's wording;
  - 401: `check: sign_in`, "sign in again to check";
  - 429, 5xx, timeout: `check: unreachable` with Try again; a 429's `Retry-After` (capped at 10
    minutes, 60 s without one) is honoured: Try again before then sends nothing (`retry_in_s`).
  - No sign-in kept (or a sign-in of another relay): `healthz` only, as before.
- **Close 4409** ("not the room from last time": it closed, maybe another has its name; said only
  to someone who holds the room's key) is terminal in the publisher (`Refused` "another room has
  this name now", blocked like a 1008; the backoff does not restart, nothing retries). The app turns
  it into `check: other_room` with `refused: true` (switches stay on, the publisher waits): "Join
  the new room" drops the id and connects by name; Dismiss switches off; Try again is not offered.
- Managed rooms are not checked by the relay against the id (protocol); the app sends it anyway
  and the relay ignores it.
