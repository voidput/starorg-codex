---
title: "LAN view: Live telemetry on your own phone or tablet"
tags: [docs, plans, specs]
status: active
updated: 2026-12-29
---

# LAN view: Live telemetry on your own phone or tablet

**In every shipped build, off until the user turns it on** (owner, 2026-12-22: "i need obs and
lan released"). The app crate's `lan` cargo feature (`crate::lan::LAN_AVAILABLE`) is in its
`default`, so the installers and the Store's `.msix` have it; the `[lan]` switch is off unless
the user turns it on, and nothing listens until then. A build without the feature
(`--no-default-features`, kept compiling and tested in CI) never opens a socket, never reads the
device file or the keyring entry, `lan_status` answers `available: false`, every other `lan_*`
command fails with `not-implemented`, and the window shows no LAN control. Tests reach a server
only on `127.0.0.1`, through the `test-loopback` feature of `crates/starorg-lan`, which only the
app crate's dev-dependency turns on.

## Scope and fixed decisions

- Shows the telemetry display's pages (Cockpit, Missions, Session) on the player's own phone or
  tablet, in its browser, on the same home network. No app to install on the device.
- Off by default. The switch, a typed address (none: automatic) and the port live in
  `config.toml` `[lan]` (`starorg_core::config::LanPrefs`; port 8766 by default). No secret and
  no device in that file.
- Every device is paired on purpose: the player opens a pairing window on the PC, the device
  proves it saw the QR code or the typed code, and the player accepts it on the PC after
  comparing a 4-digit check number. Each device can be removed alone; "Remove all" also
  replaces the one secret every device key comes from.
- View only by default. A per-device "Allow actions" switch in the PC's device list (stage 5,
  done): off when a device pairs, turned on only on the PC after a confirmation, never from a
  device. See "Game actions" below.
- The remote page is the display window's pages (`DisplayShell.svelte`) with a pairing screen in
  front; it has no window controls, no Start and no settings. Alerts show there as banners,
  silent unless the device's user turns on "Sound on this device" (its own volumes, Mute and
  Critical only: [alert-sounds.md](alert-sounds.md#paired-devices-built)).

**The phone keeps its pages (2026-12-29).** The PC's display window shows cockpits only; the paired page keeps its
own tabs (Cockpit, Missions, Session, Actions, Screens, This device), drawn by the same components as before. Its
Cockpit tab still shows the place and the destination; a cockpit opened under Screens reads "Not shown here" for them.

## When it listens

All of these at once (`crate::lan::want`): the `[lan]` switch is on; Live telemetry is on; it
has a private address of this PC (see Address); the port is one Settings accepts (`lan_port_problem`: 1024 or above, not the
game's telemetry port, not the bridge's port, not the stream overlay's port; the overlay refuses
LAN view's port the same way). It stops when any of them goes, and when the app
quits (`TelemetryHost::shutdown`). A port in use is an error, never another port. Activity gets
"LAN view: listening (port N)", "stopped", "not started: <reason>" lines: never an address.

## Address

- **Automatic by default** (owner, 2026-12-21: the app picks the PC's address itself). No
  `bind` key in `[lan]`. At every start the app asks the OS which IPv4 address this PC uses on
  its default route (`crate::lan::default_route_ipv4`: a UDP socket bound to `0.0.0.0:0` and
  "connected" to `192.0.2.1:9`, a documentation address; UDP connect sends no packet, std only)
  and `crate::lan::automatic_address` decides: a private address (`bind_allowed`) is used; no
  route, loopback or `0.0.0.0` is "This PC has no network connection now, ..."; anything else
  (CGNAT, public, link-local: what some VPNs give) is "This PC's network address is not a
  private one (VPN?): type the address of your home network." and nothing listens (state
  `no_address`). A bind that fails because the address is gone looks once more
  (`LanBackend::lan_sync`; tested with a bind seam, `a_gone_automatic_address_is_looked_up_again`).
- **Known limit:** a VPN that gives this PC a private address (most consumer WireGuard/OpenVPN
  tunnels: 10.x) and holds the default route is not detected. That address passes
  `bind_allowed`, LAN view listens on the tunnel, and the card shows "10.x.x.x (private
  address), automatic", which phones on the home network cannot reach and the VPN's other
  users can. The card says only that the address is private, and under it that devices on the
  same network, including a VPN's or a shared network's other users, can reach it. The user types the home address instead. The
  later interface list (stage 4) is where this gets fixed.
- **Typed** (optional): the same validation (`parse_bind`), stored as `[lan] bind`; a typed
  address that is gone is never replaced by another one. "Use automatic" clears it (no key).
- `lan_status` carries `address` (the bound one, else the last one tried, else the typed one)
  and `address_source` (`automatic` / `manual`); the card shows "Address in use: 10.0.0.7,
  automatic" while listening and "Address: ..." otherwise (a failed bind or a refused typed
  address: nothing listens there). The pairing URL is the bound address.

## Bind rules (implemented and unit-tested)

- `starorg_lan::bind_allowed`: a private IPv4 address only (10/8, 172.16/12, 192.168/16).
  Refused: `0.0.0.0`, loopback, link-local, shared address space (100.64/10), any public
  address, every IPv6 address.
- `starorg_lan::peer_allowed`: answers peers in the private ranges only (loopback only while
  bound to loopback in tests).
- Host must be exactly `<ip>:<port>`; Origin, when sent, exactly `http://<ip>:<port>`; a POST
  needs an Origin and `application/json`; `Sec-Fetch-Site` other than `same-origin`/`none` is
  refused; no CORS. A wrong method on a known path answers `405`; any other path, an `OPTIONS`
request included, answers `404`.
- Every answer, the event stream included, carries `Content-Security-Policy: default-src
  'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self';
  connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `Cross-Origin-Resource-Policy: same-origin`.
- Limits: 32 connections, 8 per peer, 8 streams, 2 streams (a third: `429 too_many_streams`)
  and 3 sessions per device, 8
  devices, 16 KiB heads and command bodies, 1 KiB pairing bodies, 10 s read and write timeouts.
  A connection over a cap gets its `503` on a short-lived thread (at most 16 at once, past that
  it is closed without an answer), never on the accept thread.

## Routes

| Route | Who | What |
|---|---|---|
| `GET /` and the paired page's files | anyone on the LAN | `remote.html` and the exact files of its entry in Vite's `remote-manifest.json` (`lan/assets.rs`): no prefix route, no path joining, the window's own chunks are not served |
| `POST /api/pair`, `/api/pair/wait` | a device during the pairing window | `403 {"error":"pairing_refused","reason":R}` (see "Pairing refusals"), `409 {"reason":"busy"}` |
| `POST /api/session/challenge` | anyone on the LAN | a one-time challenge for that address |
| `POST /api/session` | a paired device | opens a session; `401` only for a wrong key or unknown device, `409 {"error":"challenge_stale"}` for a used, expired or foreign challenge |
| `GET /api/events` | signed | the window's telemetry events through `remote_event`, at most 5 frames a second, a comment line every second |
| `POST /api/c/<name>` | signed | the read-only views in `REMOTE_SERVED` |
| `POST /api/c/cockpit_screens` | signed, screens on | `{}`: the user's own designs (`id, name, shape, made_for, shapes, pages`); `{"id"}`: `{design, panels, looks, header}` of that one, the header row's panel among them; `{"header": true}`: `{header, panel}`, for a ready-made one; `403 screens_off`, `404 no_screen`, `400 bad_body`, `429 rate_limited` over 4 a second |
| `POST /api/c/cockpit_signals` | signed, screens on | `{"ids": [...]}` (400 at most): `{version, at_ms, values}` of those a device may see, plus `game.link`; `403 screens_off`, `400 bad_body`, `429 rate_limited` over 20 a second |
| `POST /api/c/alert_sound` | signed | `{"id"}`: the bytes of one of the user's own alert sounds, only one a sound choice names now; `404 no_sound`, `400 bad_body`, `429 rate_limited` over 4 a second |
| `POST /api/me` | signed | `{name, actions, now_ms}` (the PC's clock), and `screens: true` only while they are on, then with `screen: {id, rev}` when the PC set one: the device's name on the PC and `ready` / `device_off` / `game_actions_off` / `not_running` |
| `POST /api/c/telemetry_actions` | signed, actions ready | `{actions: [{action_name, category}], pc_only}` (the dangerous ones are not in `actions`, only named in `pc_only`; kept 30 s, an empty one 5 s, dropped when actions stop being ready); `503 list_failed` when the game's list could not be read; else `403 {"error":"actions_off","reason"}` |
| `POST /api/c/telemetry_trigger` | signed, actions ready | one press, `{"action"}` only (`400` for anything else, a confirmation included); `429 rate_limited` / `in_flight`; `403 actions_off` with the reason; `403 pc_only` for a dangerous action; `200` with the game's answer, the gate's refusal or a fixed failure text |

Anything else is `404`. Every refused signed request is `401 {"error":"unauthorized"}`; 10
failed proofs or MACs a minute from one address give `429 {"reason":"rate_limited",
"retry_after":N}` with `Retry-After: N` (the seconds left of the 60 s block; a failure while
blocked does not end the block early; one Activity line when a block starts). A guard refusal is
`403 {"reason":"not_allowed_origin","detail":<rule>}`. What the guard or the body rules refuse
(cross-site, wrong `Origin` or `Host`, wrong content type, no or too long a body) is not counted:
any web page open on a paired phone can send those.

## Pairing protocol

- A window opens only from the PC: 120 s, one device; closed after 5 bad proofs, or 3 from one
  address (while a device waits for the PC, bad proofs get the `403` but do not close it; only a
  valid proof hears `409 pairing_busy`). The PC shows `http://<ip>:<port>/#q=<S>` (`S` = 16 random bytes, base64url; the
  fragment never leaves the device's browser and the page removes it from the address bar) and
  a code `C` of 8 symbols from `23456789ABCDEFGHJKMNPQRSTUVWXYZ`, shown `XXXX-XXXX` (about 40
  bits). The typed code is stretched: `x1 = HMAC(C, "codex-lan/v1/code")`,
  `x(i+1) = HMAC(C, x(i))`, 10 000 rounds.
- `P` = `S` or the stretched `C`. Steps:
  1. device: `POST /api/pair {nonce, name, via, proof = HMAC(P, "pair|nonce|name")}`;
  2. PC: `{request, server_nonce}`; both sides show `check = u32be(HMAC(P, "check|nonce|server_nonce")[0..4]) % 10000`;
  3. the PC asks "<name> asks to pair, check number NNNN" with Accept / Decline;
  4. device polls `POST /api/pair/wait {request, proof = HMAC(P, "wait|request")}` (the request
     id travels in plain HTTP; without `P` a poll gets the `403`); on Accept it gets
     `{device, wrap, tag}`:
     `wrap = K_d XOR HMAC(P, "wrap|nonce|server_nonce|device")`, `tag = HMAC(K_d, "tag|device")`.
     The answer is not taken by the first poll: it is served to every poll with the wait proof
     for 2 minutes (`pairing::DECISION_KEPT`), or until the accepted device opens its first
     session, because the request id and the wait proof both travel in plain HTTP and a replayed
     poll must not take the answer from the device. A replay learns nothing from it: the pad is
     an HMAC under `P` and the tag is keyed with `K_d`. Only its first serve tells the PC's
     panel; served again to an address that already had it (a replay, or a lost reply: the
     device stops polling once answered) it counts toward that address's request limit
     (`pairing::Served`), so replays during those 2 minutes end in `429`.
- Keys: one master secret `M` (32 bytes from the OS random source) in the keyring
  (`tokens::Slot::LanMaster`, an owner-only file without a keyring);
  `K_d = HMAC(M, "codex-lan/v1/device|" + id)`, never stored on the PC. The device list is
  `lan-devices.json` in the config folder, owner-only: id, name, times, `allow_actions`,
  `paired_by`. No secret and no address at rest.

### Pairing refusals

Added 2026-12-21 after the first real-phone test showed one sentence for every refusal. The
reason `R` a refused step carries, and the page's sentence for it (`lib/remote/view.ts`
`pairFailText`; a client-side exception shows its name only, never the code):

- `no_window`: no window open and the proof fits none that ended lately (cancelled, the drawer
  closed, the app restarted). Counted as a failure.
- Every refusal but `busy` counts toward the address's request limit (10 a minute, then `429`),
  a replay of a captured `/api/pair` or `/api/pair/wait` body after its window ended too; only
  a wrong proof in an open window counts toward closing that window. A stale phone stops after
  its first answer, so it still hears `expired` or `locked`.
- `bad_code`: a wrong proof while a window is open (a mistyped code, another window's link);
  `bad_request` for a malformed body. Both counted, and they close the window as before.
- `expired`, `locked`: only for a proof made with the code of one of the last 4 windows that
  ended in the last 15 minutes (`pairing::Retired`): ran out, replaced by "New code" or used
  (`expired`), closed after wrong codes (`locked`). It is no guess: it never closes a window
  (it does count toward the request limit, above). A poll
  (`/api/pair/wait`) of an ended window's request hears how it ended only with the request's
  wait proof (`Retired` keeps the request's key); the request id alone (it travels in plain
  HTTP) gets `no_window`, counted. A guesser hears `bad_code` or `no_window`, and `locked` only
  from the one wrong try that closed the window; none of these says anything about the code.
- The wrong code that closes the window (3 from one address, 5 in all) hears `locked`, counted;
  later wrong tries, from that address too, hear `no_window` (true: none is open). The PC's
  panel is told at once and says "Closed after too many wrong codes".
- `busy`, `declined`: as before. Accept or Decline ends the window at once (no live QR after
  it); the answer waits with the ended window for the device's polls (above), even after a New
  code or a Cancel.
- A device the PC accepted but whose pairing never finished on the device (its last poll
  lost) is listed with "never connected" (no signed request from its page yet,
  `last_seen_ms` null) and can be removed like any other.

Every refused step writes an Activity line: the reason in words and the device's address class
(`10.x`, `172.16-31.x`, `192.168.x`), never a code, secret or address; at most one line a minute
per address class and reason (the next says how many were left out), and the same for the
block line; at most 3 such lines per address class every 10 minutes, past which one summary
line per address class and 10 minutes says how many were not listed; and at most 4 such lines
in all (every class, their summaries included) every 10 minutes, past which one summary line per
10 minutes says how many were not listed (`lan::LineLimit`). A peer on the LAN that keeps trying,
even rotating through the address classes, gets at most 5 lines in 10 minutes (30 an hour), so
it cannot push the owner's history (500 lines) out of Activity in less than 16 hours. The warning that a window closed after wrong codes is written every time, on a
line of its own: it happens at most once per window, and windows open only from the PC.

"New code" (`lan_pair_renew`) on the pairing panel (drawer and card) replaces the window in one
step (new code, QR and countdown; the old code hears `expired` at once); refused while a device
waits for Accept or Decline, checked and replaced under one lock (`Pairing::open_unless_waiting`,
`lan_pair_begin` too). While a device waits, New code is `aria-disabled` (still focusable) with
its reason shown and linked. `LanStatus.pair_ended` (`expired`, `locked`) says how the last
window ended while none is open, until Cancel (the drawer closing, or the block's Close), a new
window, LAN view off, or 15 minutes; the panel shows "Code expired" / "Closed after too many
wrong codes" with New code instead of a dead QR (also when its own countdown reaches 0 first),
as a status, and moves focus to its New code when it replaced the focused button.

The page cleans the device name as the PC does (`cleanDeviceName`, as `devices::clean_name`):
an emoji with a variation selector or joiner is no longer refused as `bad_request`.

The paired page reads a QR link opened again in the same tab (`hashchange`, no reload): before,
a tab left open from an earlier code kept that code and every new scan failed as a wrong code.

## Request signing

- `POST /api/session/challenge {}` -> `{challenge}` (16 random bytes, for that address only,
  once, 30 s; 4 per address, 256 in all), then
  `POST /api/session {device, nonce, challenge, mac = HMAC(K_d, "open|" + nonce + "|" + challenge)}`
  -> `{sid, server_nonce}`; `K_s = HMAC(K_d, "session|nonce|server_nonce")`. The challenge is
  taken before the MAC is checked, so a captured open is refused when sent again. Memory only,
  10 idle minutes; 3 per device, and a new one replaces the oldest session without an open
  event stream (a device holds at most 2 streams, so one always exists).
- The page forgets its key only when `/api/session` itself answers `401` (the PC no longer
  knows the device). A request refused twice with a fresh session is an error, not an
  unpairing.
- `Authorization: CodexLan sid=<sid>,n=<n>,mac=<hex>`,
  `mac = HMAC(K_s, "v1\n" + METHOD + "\n" + path + "\n" + sid + "\n" + n + "\n" + hex(sha256(body)))`,
  `n` strictly increasing per session (the page sends one request at a time). Constant-time
  compare; the parser reads at most 256 bytes and refuses duplicates and unknown fields.
- Removing a device ends its sessions and streams at once.
- HMAC-SHA256 is `sha2` in Rust and hand-written TypeScript on the page (plain HTTP has no
  `crypto.subtle`); both are checked against FIPS 180-4 / RFC 4231 vectors and the shared
  fixture `fixtures/lan-crypto-vectors.json`.

## Game actions (stage 5)

Owner ask 2026-12-21 ("LAN view have buttons/actions?" -> "add actions and things"). Code:
`src/lan/actions.rs` (the only LAN view code that presses), `ActionsPad.svelte` (the Actions
page, shared with the PC's display window: `remotePad` here, `localPad` there;
lib/actionsPad.ts), `LanDeviceList.svelte`.

- First the device's limits (below): the per-device rate and in-flight check runs before the
  three gates, so a device with actions off that presses too fast is answered `429`, not
  `403 actions_off`.
- A press goes through only while all three hold, checked at every press: the device's own
  "Allow actions" (`lan-devices.json` `allow_actions`), the app's "Allow game actions"
  (`TelemetryBackend::telemetry_triggers_active`), and a live stream connected to a game
  (`TelemetryHost::game_running`: not stopped, not a replay).
- The device's limits (`actions::Limiter`, memory only, checked first as above): 4 presses a second (a press
  refused as in flight counts too) and one in flight per device; a press still in flight keeps
  its slot when the device is revoked. Just before the press the device's switch is read again
  and its session must still be open, so a revoke between the request and the press refuses it.
- Dangerous actions (`starorg_telemetry::trigger::is_dangerous`: self destruct, eject, power
  off...) are never pressed from a device: they are left out of the list (named in `pc_only`
  so the page can say "Pressed on the PC only") and a press of one is `403 pc_only`, by the
  same predicate as the list (`is_pc_only`: the static table plus the names the last list
  marked `pc_only`). A device's
  own confirmation never counts (the bridge's rule: a client's confirm alone is not enough;
  LAN view has no PC-side approval list, so it presses none).
- Then the Actions tab's own gate (`TelemetryHost::trigger` through
  `TelemetryBackend::telemetry_lan_press`, never confirmed): the game's list, one press of an
  action in flight from any client, the 1 s debounce. No second action list and no second
  gate.
- One tap is one press: the body is `{"action"}` only; a hold, a repeat, a confirmation or any
  other key is `400`. The device's page has no hold button and nothing that repeats.
- Signed like every request (`Authorization` with a counter that only goes up): a captured
  press is `401` when sent again, and the page's own requests are not CSRF-able (no cookie, the
  key is in the page origin's storage, Origin and JSON required).
- Every press that reaches the game is one Activity line, `LAN view: <device> pressed
  <action>: <answer>`. Refused presses (rate, in flight, actions off, `pc_only`, the gate's
  refusals) go through the bridge's `RefusedLines` rule per device: the first of a 10 s window
  is written, the rest counted into one line `LAN view: <device>: N more presses refused
  (counted, ...)` when the window ends (or at once when the device is removed or the server
  stops). So a device cannot push its own press lines out of Activity (it keeps 500). Never a
  key, session, counter or address. Turning "Allow actions" on or off, renaming and removing
  are Activity lines too; a failed save of a rename or of the switch turned on leaves the
  device as it was, in memory and on disk. A revoke fails closed: the switch turned off stays
  off in memory and the device's sessions end even when `lan-devices.json` cannot be written
  (the PC shows the error; the file still says on until the next save), the same as Remove.
- Revoking: turning the switch off ends the device's sessions and streams at once (its next
  press with the old session is `401`; a fresh one gets `403 device_off`); removing the device
  ends them too; "Allow game actions" off refuses the next press.
- The device's page: an "Actions" tab only while `/api/me` (asked every 4 s) is not
  `device_off` (the page leaves the Actions page when the tab goes); big buttons grouped by
  category; while game actions are off on the PC or the game is not running, the reason and
  no button (the same however the page got there); a press refused as actions off updates the
  page at once; Sent / Not sent on the button and the reason below; "Pressed on the PC only"
  names the dangerous ones.
- "And things": "This device" on the page (its name on the PC, the PC's address, "Sound on
  this device", "Forget this device", which deletes the key in that browser after a
  confirmation), and alert banners for the alerts that came with the stream (the PC's toast
  times; a tap closes one; sound only after "Sound on this device", which is under "This
  device" at any time and with the banners; an own sound file comes by
  `/api/c/alert_sound`).
- **Layout by room, not device.** Container queries, never a user-agent guess (`RemoteBar`
  `@container/rbar`, the cockpit's `@container/tele`, the Actions page's `@container/pad`): one
  slim bar row from 40rem (phone lying down, tablets), on a narrower bar the tabs take a row of
  their own and scroll sideways (`touch-action: pan-x`); lenses `auto-fill` at least 5.25rem
  (never fewer than two), the on-foot block and the Actions page one grid of equal buttons; the
  quick bar one sideways row. `100dvh`, `env(safe-area-inset-*)` on every side. Tap only (no
  hold sent, dangerous ones "On the PC only"); tap buttons keep `touch-action: manipulation`, so
  a drag over one scrolls. `render-remote.cjs` checks 390x844, 360x740, 740x360, 844x390,
  768x1024, 1024x768 (and 820x1180, 1180x820), dark and light, in a ship, on foot, stale: no
  overflow (document or inside the page), 44x44 targets 8 px apart, no word cut off, one bar
  row lying down, bar and quick bar at most 40% of the height.

## Served and not served

Served (`lan/project.rs` `REMOTE_SERVED`): `telemetry_status`, `telemetry_missions`,
`telemetry_mission_cooldowns`, `telemetry_sessions`, `telemetry_usage`, `telemetry_history`,
`telemetry_control_states`, and the event stream. Each answer is built by allowlist
(`remote_status`, `remote_event`) or scrubbed (`scrub`: every `path` and every `giver`
emptied, every `error` text replaced). Each event also carries one word of the PC's own, `maker`,
for the ship maker theme ([maker-theme](maker-theme.md)): `null` while Appearance > Ship maker is
Default, else the maker id of the ship the event shows, `other` or `none`. No other setting is
served.

Never served: the game telemetry passphrase; any file path (USER.cfg, recordings, history files,
the schema's origin, install folders: installs get opaque ids); the wallet balance and the
player's name (`bridge::MASKED`); People and the handles Game.log names; a contract's giver
(for a player-made contract it is a player) and the frame's `actor.state.tracked_contract`
(its details carry the giver; the pages read the tracked contract from the missions view);
recording names; the launcher's
variables; the loopback endpoint; settings, Activity, alerts settings; start, stop, record,
replay control; holds, repeats and macros; dangerous game actions; the PC's own LAN view
commands (pairing, rename, the "Allow actions" switch, a device's cockpit screen, remove: `lan_*`, all in `REMOTE_NEVER`,
tested as `404` with a signed request); every command not in the served list (`REMOTE_NEVER`
names the dangerous ones). Game actions only as above (`actions::REMOTE_ACTIONS`:
`telemetry_actions`, `telemetry_trigger`; in neither list). The page refuses unserved
commands before sending (`lib/remote/transport.ts`: `call` refuses `telemetry_trigger` too;
only the Actions page's `actions.press` sends a press).

Served as the game sends them, like the bridge: the rest of `frame.raw` (ship name, seat,
shard keys), the Game.log view without People, the session's wallet changes and payouts in the
missions view (no balance), and contract titles. A title is the game's text; the title of a
contract another player made can carry that player's handle, as it does in the game. The
canary test puts a made-up handle in the giver and the tracked contract and checks every served
byte; it does not and cannot check titles.

### Screens on devices

A paired device can show screen designs (`lan/screens.rs`, `lib/remote/screens.ts`,
`components/remote/RemoteScreens.svelte`). Facts and decisions:

- **A switch per device** (`Device::screens`, `#[serde(default)]`: off for a device paired before
  it). The pairing question carries it, on; a window that does not send it means off. It is read
  at every request, so turning it off counts at the next one; a failed save leaves it off and
  is tried again with the next request (as a revoked "Allow actions" is). The tick is fresh for
  each request, and Activity says "paired X (screens on)".
- **A rate per device and route**: 20 value requests and 4 screen requests a second (two windows), else `429`;
  the page then shows what it has and asks again a second later.
- **Two routes of their own**, not commands: `telemetry_signals` and `cockpit_layouts_get` stay
  `404`, and `REMOTE_SERVED` is unchanged.
- **Signals by allowlist** (`may_see`): plain class only, whole families for the ship, its
  controls, alerts, missions and the body, `game.*` by name. Held back of the plain ones: the
  four CrimeStat ones (`alert.fired` counts them), `game.log.place`,
  `game.log.jurisdiction_changed`, `game.log.last_event` (one of its texts is "Jurisdiction
  changed (2)"), every `game.log.watch*`. Armistice and monitored-space readings are served:
  `game.armistice`, `game.log.armistice_*`, `game.log.monitored_*`. The alert summaries are counted
  without CrimeStat alerts. A test counts both sides, so a new signal needs a decision; another plays one made-up game with
  and without CrimeStat, a jurisdiction change, watch hits and another place, and the answers must
  be equal, so a summary or count made of held-back values cannot slip in. The bus's sequence
  number is not sent: it moves with those values too; the page numbers its answers itself. This is
  stricter than the phone's own pages, whose event stream carries the raw frame and Game.log's places
  (above); the switch does not change what those get.
- **A design is rebuilt** from a list of field names (a test compares it with `panel.ts`), only
  with the user's panels and looks it names; `pack_items`, unknown fields, overlay sources and
  other designs stay out. Every word of an element that reads a log
  watch (bound to it, shown, enabled or picked by a rule on it, or inside a stack with such a case;
  however the id is written) is dropped; icon, style, tone and the like pass only as plain words; a text the
  user wrote is the user's. The page then runs the parsers it uses for the app's own file.
- **Set from the PC, per device** (owner, 2026-12-24: a paired device has a cockpit selection of its
  own, independent of the PC and of other devices). `lan_device_screen { id, screen: string | null }`
  from the device's row ("Cockpit screen"); a display set uses the same command for its device lines
  ([display sets](telemetry-display-window.md#several-displays-and-display-sets-20)). A new choice wins once:
  the device compares its number (`screen_rev`) with the last one it followed, for unequal, not for
  greater, so a restored device file or a number that starts again is followed too; a new pairing
  has a new device id and counts from the start. "Open it now" sets the same screen again. The
  stream only says "ask now" (`event: me`, no content, that device's streams only); the choice is
  in the signed `/api/me`, so no new route. The screen a device shows is not reported back: the PC
  lists what it set. No live close when an open screen is deleted on the PC: the device finds out
  when it next reads it.
- **Not offered:** screens from packs, and pack panels inside an own screen (they read as
  missing). Duplicating one makes it the user's.
- **Presses** use `actions.press` and nothing new. The PC never looks at a design to decide: it
  checks the name the device sends, against the game's list, the device's switch, "Allow game
  actions" and the dangerous list. Body: `{"action"}` only. There is one switch per device, not
  one approval per action.
- **Load:** one lazy chunk (`assets.rs` `LAZY_SCREENS`), about 100 to 120 kB gzip, fetched when
  the tab is first opened; the first load grew by about 1 kB. Values are read 5 times a second at
  most, none while the page is hidden or no screen is open.
- **Checked** in a headless browser against the harness on 127.0.0.1 (pair, open, press, reload,
  hide). Not verified: a real phone or tablet; the page does not keep the device awake.

## Threat table (home LAN)

| Attacker | Wants | Answer |
|---|---|---|
| Unpaired device or guest on the LAN | view, press, pair | Sees only the pairing page; every data route needs a valid MAC; pairing is closed unless the player opened it and accepts on the PC |
| Passive sniffer on the same Wi-Fi | steal a credential, end the device's session | Device keys never cross the network on the QR path; a session opens only with a one-time challenge for the sender's address, and requests carry a counter, so a captured open or request cannot be sent again; a pairing poll needs `P`, so the request id alone gets nothing. The telemetry itself is readable (residual) |
| Active tamperer | inject script, change values, press | Not prevented by plain HTTP (residual). Script injected into the page could use the device's key, so on a device with "Allow actions" on it could press actions within the same gate and rate, each in Activity: allow actions only on a network you trust |
| Web page in a browser on the paired device | ride the pairing, lock the device out | No cookie or ambient credential; the key is in the page origin's storage; Origin and JSON required; no CORS; what the guard refuses is not counted toward the address's block |
| Peer holding connections open | stall the server | Over-cap connections are answered off the accept thread |
| Web page in a browser on the PC | reach the server | Same checks; that browser holds no key; pairing closed by default and limited |
| DNS rebinding | read through its own name | Host must be the exact address; the attacker's origin has no key |
| Internet | reach it | Private-address bind and peers only; no port mapping, relay or cloud |
| Someone holding a stolen or borrowed paired phone | press actions in the game | "Allow actions" is off unless the player turned it on for that device on the PC; it needs "Allow game actions" and a running game too; dangerous actions are never pressed from a device (not listed, `403 pc_only`, a device's confirmation never counts); every press that reaches the game is in Activity with the device's name, and refused ones cannot push those lines out (first written, the rest counted); Remove (or the switch off) on the PC refuses the next press at once (residual: while all three are on, that phone can press non-dangerous actions until the player notices) |
| Passive sniffer replaying a press | press again | A press is a signed request with a counter that only goes up: sent again it is `401` (tested) |
| Web page on the paired phone (CSRF) | press through the phone's browser | No cookie or ambient credential; the key is in the page origin's storage, a foreign page cannot sign; Origin and JSON required |
| A device pressing fast (bug or abuse) | flood the game with inputs, or Activity with refusals | 4 presses a second and one in flight per device (`429`; in-flight refusals count toward the rate), plus the gate's per-action in-flight and 1 s debounce; no hold, repeat or macro in the body; refused presses write one line per 10 s per device plus a count (tested) |
| A device trying to allow itself | turn its own "Allow actions" on | No route: `lan_device_update` and every `lan_*` command are `REMOTE_NEVER` and answer `404` to a signed request; the switch is set only on the PC after a confirmation (tested) |
| A device without the screens switch, or a changed page on one with it | read screens, or signals it may not have | `403 screens_off` at every request; ids outside `may_see` are left out of the answer; ids of a screen match exactly or get `404`; no route writes (tested) |
| A paired device, or a changed page on one | read the player's own sound files, or learn what is in the library | Only the bytes of a sound a choice on the PC names now, by its opaque id, with Notifications not Off; any other id gets the same `404 no_sound`; no name or path in the answer; 4 a second; removed: refused at once (tested) |
| A shared design with a key labelled as something else | make the player press another action | A press sends the action's own name through the same gate; the import review names every key's action on the PC, and dangerous ones never go from a device |
| A device the player stopped trusting | keep pressing | Switch off or Remove: its sessions and streams end at once, the next press is refused, a press already on its way is checked again just before it reaches the game (tested) |

## Residual risk, in plain words

The connection between the PC and the device is plain HTTP: it is not encrypted. Anyone who can
watch traffic on your network can see the telemetry shown on your device. They cannot pair or
use the device's access just by watching. Someone who can change traffic on your network could
change what the page shows or what it does, and on a device you allowed to press actions, press
them (each press still shows in Activity). Use LAN view only on a home network you trust,
never on public or shared Wi-Fi. With the typed code (not the QR), someone who recorded the
pairing could try every code offline; scanning the QR is safer.

The device keeps its key in the browser's storage for the address and port of the PC (for
example `http://192.168.1.20:8767`). To the browser, any host with the same address and port is
the same site, on any network: a host on another network (a hotel, a friend's home) that has the
same private address and port and serves its own page could read that key if the page is opened
there. The key only works back on the home network, so this needs two things to line up, but it
is one more reason to open the page only at home.

## Terms check (facts for the owner; no legal conclusion)

| Term (short form) | What the design does |
|---|---|
| Free only | No paid gate, no account; the same MIT app |
| Unofficial marking | The pairing page carries the same unofficial fan project line as `README.md` |
| Only player-initiated actions | Off unless the player turns on "Allow actions" for one paired device on the PC (with "Allow game actions" on and the game running): then one tap on that device is one press, through the same gate as the Actions tab, no hold, repeat or macro, at most 4 a second, each in Activity; dangerous actions (self destruct, eject...) only on the PC, never from a device; no device can turn its own actions on |
| Telemetry stays on the player's device; no pooling | Data leaves the PC only to devices the player paired, on the same private network; no cloud, relay, account or analytics; one PC serves one player's stream; the device keeps only its key and page choice |

"On the player's device" is read here as "the player's own devices at home". That is an
interpretation for the owner to weigh.

## Not verified

- No real phone or tablet has opened the page; no LAN address has been bound outside unit tests.
  Firewall prompts (Windows), default-deny firewalls (Linux) and the Store package's firewall
  rule after an update are untested (the user docs say what to expect: `docs/windows.md`,
  `docs/linux.md`).
- Safari and Chrome on phones: streaming `fetch` bodies, `localStorage` on a plain-HTTP origin,
  and the page's look at real sizes (renders are headless Chromium).
- Actions from a device (stage 5): pressed only through the mock backend's synthetic game in
  tests and the in-browser demo in renders; never against the real game from a phone.
- Size on a phone: the served files are the remote entry's static imports only (no lazy
  chunk: not the in-browser mock, not the window's IPC bridge), about 600 KB with the fonts,
  sent uncompressed; load time on a slow Wi-Fi is not measured.

## Sentences that had to change before it shipped

Done with the release (2026-12-22): `docs/privacy.md` has a Network table row and a section
"LAN view (off by default)", and its Live telemetry exceptions no longer say "no shipped build";
`docs/user-guide.md` has "LAN view (phone or tablet)"; `docs/windows.md` and `docs/linux.md`
have the firewall notes; the in-app privacy lines already switch while LAN view listens
(`lib/telemetry.ts`, `lanSharing`). The list as it was:

- `docs/privacy.md` "Network" intro: "Turn both off and the app's own code makes **no network
  request**." (true, but needs a line that LAN view, when on, listens on the home network.)
- `docs/privacy.md` Live telemetry: "the game's local telemetry API new in 5.0. Nothing leaves
  this PC." and "It talks only to `127.0.0.1` on this computer (any other address is refused)
  and only while the switch is on and the Live telemetry screen is open." Plus a new section
  "LAN view (off by default)".
- `docs/user-guide.md` Live telemetry: "Nothing leaves the computer: the app talks to `127.0.0.1`
  only, refuses any other address, records nothing unless you turn on **Record sessions**, and
  sends nothing anywhere"; the quoted in-app line "Nothing leaves this PC." (twice) and "with the
  note that nothing leaves this PC under it".
- `docs/store-listing.md`: "With the default settings the app makes no network request at all."
  (stays true; the listing must still disclose LAN view.)
- In the app: `SettingsRail.svelte` "on this PC only"; the Live screen's "Nothing leaves this
  PC." lines; the header comment of `contract/telemetry.rs` "Nothing about any of them goes to
  the network".

## Stages

1. **Done.** Crate `starorg-lan` (guard, exact routes, limits, security headers, loopback-only
   test bind), `LanHost` lifecycle, `[lan]` prefs, contract and mocks, developer-only card.
2. **Done.** HMAC in Rust and TS with vectors and a shared fixture; pairing window; Accept /
   Decline on the PC; device file; keyring slot; the device's pairing screen.
3. **Done.** One `deliver_event` at every place the telemetry host hands an event to a window;
   projections with a canary test; served / not-served walk; the pump cannot press;
   `DisplayShell` extraction; remote transport; second Vite entry; `render-remote.cjs`.
   Background stream (2026-12-21): while a paired device has its event stream open, LAN view
   holds the live stream by the telemetry bridge's rule (`telemetry_bridge_sync`: Live
   telemetry on, an offered channel with the telemetry line): started with the Live page
   closed, kept when the page lets go, released 10 s after the last device's stream closed.
   When it cannot start, the device's `telemetry_status` carries `lan_note` (`no_line`,
   `start_failed`) and its Stopped standby says so; the page reads the status 1 s after its
   stream comes up and every 5 s while it is up (`STATUS_POLL_MS`), so a note set after it
   connected shows. A stream whose page sent no signed request for 90 s (`STREAM_IDLE`) is
   dropped, so a phone gone without closing the connection does not hold the stream until the
   OS gives up on the socket. A release whose 10 s grace outlived a newer open or close does
   nothing (a phone that leaves, comes back and leaves keeps the stream a full grace after the
   last leave), and `telemetry_bridge_sync` runs its passes one at a time without waiting
   (`TelemetryHost::try_sync_gate`: a sync that finds a pass running leaves a flag and returns;
   the running one makes another pass after its own), so a slow start never freezes the PC's
   Stop or Settings and the last change still wins. The PC's card no longer promises that a device never starts the
   stream: "Start, Stop or Record (the PC reads the game by itself only while Live telemetry is
   on and a paired device has its page open)".
   Review fixes (PR #115): one-time session challenges, the open never ends a streaming
   session, the page forgets its key only on `/api/session` `401`, guard refusals not counted,
   no early unblock, givers and the tracked contract out of every served byte, over-cap `503`s
   off the accept thread, pairing polls with `HMAC(P, "wait|request")`, no "busy" without a
   valid proof, device names without format and separator characters. Second pass: replayed
   frames and frames that fired alerts go through the 5-a-second cap (their alerts and link
   changes still arrive whole); no event is built for LAN view without an open stream; the
   paired page's standby has no Start and no setup steps; a reconnect banner (1, 2, 5, then
   every 10 s) and a "Removed on the PC" screen; only static imports are served; tests drive a
   frame through the telemetry host's own delivery and check the frame cap and a port in use.
4. Partly started: the address is automatic (the default route's private address, above),
   typed only on request.
   **QR code: done.** `lan_pair_qr` answers the open window's `#q=` URL as an SVG drawn in Rust
   (`src/lan/qr.rs`, the `qrcode` crate, MIT OR Apache-2.0, default features off, SVG only, an
   optional dependency of the app crate behind the `lan` feature; a dev-dependency for tests),
   error correction M, a quiet zone of 4 modules, black on white in both themes; `null` while
   no window is open. The LAN view card shows it at 200 px in a white padded box as an
   `<img>` data URL (never markup; the main window's CSP gained `img-src data:` for it), the
   URL text below it, and asks again for each new window; it goes when the window closes,
   expires, is cancelled or used. The secret is never logged, never in Activity, and `Debug`
   leaves it out; the samples use the fixed fake URL. Tests read the SVG back to the URL with a
   small reader (format bits, mask, zigzag, blocks, segments), and check a new window gives a
   new code and none without a window.
   **Device list: done** with stage 5 (below).
   Not started: a list of every interface to pick from, Live-page chip, rail text.
   **Turned on (2026-12-22, owner's yes):** `lan` is in the app crate's `default`; `qrcode` is
   in the shipped tree (THIRD_PARTY_NOTICES.md). The card lost its "Developer build only" line
   and says what LAN view is, the port, who can reach it and the Windows firewall question
   (`LAN_ABOUT`, `lib/lanAddress.ts`); firewall texts are in the user docs.
5. **Done** (owner ask 2026-12-21): the paired-device list on the PC (name, online or last
   seen, when and how paired, Rename, Remove, Remove all, "Allow actions" with a confirmation;
   `LanDeviceList.svelte` on the LAN view card), the action routes and their gate ("Game
   actions" above), the device's Actions tab, "This device" and the alert banners. Tests:
   `lan/tests.rs` (the gate matrix, a replayed press, 4 a second, revoking drops the
   sessions, no secret in Activity, the served lists, a refused flood writes one line and a
   count, a device never reaches `lan_*`, dangerous actions `pc_only`), `lan/actions.rs` (the
   limiter, in-flight refusals counted, the held refusals, a revoke keeps the slot in flight),
   `lan/devices.rs` (a failed save rolls back, except a revoke, which fails closed; also over the
   socket in `lan/tests.rs`), `lanremote.test.ts`, `lanpair.test.ts`. Not
   verified: a real phone (touch, audio after a tap).
6. User docs: done with the release (above). Real-device checks: not started.
