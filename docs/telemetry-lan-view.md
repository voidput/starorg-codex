---
title: "LAN view: Live telemetry on your own phone or tablet"
tags: [docs]
updated: 2026-12-25
---

# LAN view: Live telemetry on your own phone or tablet

LAN view shows the telemetry display's pages (Cockpit, Missions, Session, and Actions when
allowed) in the browser of the player's own phone or tablet, on the same home network. Nothing
is installed on the device. This note says what the code does. The user side is in the
[user guide](user-guide.md#lan-view-phone-or-tablet), the data side in
[privacy](privacy.md#lan-view-off-by-default), the design in the
[spec](plans/specs/telemetry-lan-view.md).

Code: `crates/starorg-lan` (transport, bind and peer rules, Host and Origin guard, headers,
HMAC), `app/src-tauri/src/lan.rs` and `lan/` (pairing, devices, sessions, what is served,
actions, QR), `app/src-tauri/src/contract/lan.rs` (commands, port rule), the PC's card
(`app/src/components/settings/LanSection.svelte`, `PairingPanel`, `LanDeviceList`) and the
device's page (`app/remote.html`, `app/src/remote.ts`, `RemoteApp.svelte`, `app/src/lib/remote/`).

## Where it is and when it listens

- In every shipped build: the app crate's `lan` cargo feature is in `default`. A build without
  it never opens a socket and shows no LAN control.
- **Which game it shows.** With no Live telemetry page open the PC picks the channel: the one whose
  game runs, else the one shown last, else the default channel. It matters when more than one
  channel's `USER.cfg` has the telemetry line.
- **A refresh keeps a pairing going.** The page waits on for the PC's Accept after a refresh, for up
  to five minutes, in that tab.
- **Off until the user turns it on.** The **LAN view** card (Settings > LAN view, and the
  same card on Live > Sharing) has **Turn on** / **Turn off**, the address (blank:
  automatic), the port, **Pair a device** (only while listening) and the paired devices. The
  Live telemetry page's **Telemetry settings** drawer has a **LAN view** switch, a status line,
  **Pair a device** and a link to the card.
- `config.toml` `[lan]` holds the switch, a typed address (none: automatic) and the port. No
  secret and no device.
- It listens only while all hold (`lan::want`): the switch is on, Live telemetry is on, the port
  passes `lan_port_problem` (1024 or above; not the game's telemetry port, the bridge's or the
  stream overlay's), and there is a private address (below). A port in use is an error; it never
  moves to another port. It stops when any of these goes and when the app quits.
- Turning it off (or Live telemetry off) stops the server and drops every session, challenge,
  stream, the pairing window and the press limits. Devices stay paired and open a new session
  when it listens again.
- Activity: `LAN view: listening (port N)`, `stopped (port N)`, `not started: <reason>`.

## Address and port

- Port **8766** by default (the bridge uses 8765).
- **Automatic:** at every start the app asks the OS which IPv4 address it would use on the
  default route (a UDP socket "connected" to `192.0.2.1:9`; no packet is sent). A private address
  is used. Otherwise nothing listens and the card says "This PC has no network connection now,
  ..." or "This PC's network address is not a private one (VPN?): type the address of your home
  network." A bind that fails because the address is gone looks once more.
- **Typed:** the same check (`parse_bind`); a typed address that is gone is not replaced.
  **Use automatic** clears it.
- **Bind rule** (`starorg_lan::bind_allowed`): RFC 1918 IPv4 only (10/8, 172.16/12, 192.168/16).
  Refused: `0.0.0.0`, loopback, link-local, 100.64/10, public, all IPv6. A loopback bind exists
  only behind the crate's `test-loopback` feature, for tests.
- **Peer rule** (`peer_allowed`): only sources in those private ranges get an answer; others are
  closed unanswered. A router port forward cannot expose it.

**VPN caveat.** A VPN that gives this PC a private address (often 10.x) and holds the default
route is not told apart: that address passes the bind rule, LAN view listens on the tunnel,
phones at home cannot reach it, and other users of that VPN can (their addresses are private,
so the peer rule lets them in). The card shows "10.x.x.x (private address), automatic" and
under it: "Devices on the same network can reach it, including other users of a VPN or a shared
network (dorm, hotel, office) that gives this PC this address." The fix is to type the home
address. A list of interfaces to pick from is not built.

**Firewall.** The card says "Windows may ask whether to allow it on private networks the first
time it listens." What to answer, and Linux rules, are in
[Windows](windows.md#lan-view-the-stream-overlay-and-the-firewall) and [Linux](linux.md). The
app adds no firewall rule itself.

## Pairing

- Only from the PC: **Pair a device** opens a **120 s** window for one device. The panel shows a
  QR code, the URL `http://<ip>:<port>/#q=<S>` (`S`: 16 random bytes in the fragment, which the
  browser never sends), and a code of 8 symbols from `23456789ABCDEFGHJKMNPQRSTUVWXYZ`, shown
  `XXXX-XXXX` (about 40 bits), to type at the plain URL. **New code** replaces the window.
- The pairing key `P` is `S` (QR) or the code stretched with 10 000 HMAC rounds. The device
  proves it holds `P`; both sides show a **4-digit check number**; the PC asks "<name> asks to
  pair. Check number NNNN: accept only when the device shows the same." with **Accept** /
  **Decline**. Nothing pairs without Accept.
- On Accept the device gets its key `K_d = HMAC(M, "codex-lan/v1/device|" + id)`, masked with a
  pad only a holder of `P` can make. `K_d` is never stored on the PC.
- 5 wrong proofs, or 3 from one address, close the window. A refused step is `403` with a reason
  and one rate-limited Activity line with the address class (`10.x`, `172.16-31.x`,
  `192.168.x`), never a code, secret or address.
- **On the PC:** `lan-devices.json` in the config folder, owner-only: id, name, when added, last
  seen (to the minute), `allow_actions`, `screens`, `screen` and `screen_rev` (below), how it
  paired; no key, no address. One master secret
  `M` (32 random bytes) in the OS keyring (an owner-only file without one), made at the first
  pairing. At most **8** devices.
- **On the device:** `codex-lan-device` in the browser's `localStorage` for the PC's address and
  port: the device id and `K_d`. **Forget this device** on the page deletes it.

## Sessions and signing

- A session opens with a one-time challenge (30 s, for the asking address only) and an HMAC
  under `K_d`. Sessions live in memory and end after 10 idle minutes.
- Every other request carries `Authorization: CodexLan sid=..,n=..,mac=..`: HMAC-SHA256 under
  the session key over method, path, session, counter and the body's hash, compared in constant
  time. The counter must go up, so a captured request is `401` when sent again. The page's HMAC
  is hand-written TypeScript (plain HTTP has no `crypto.subtle`), checked against the same
  vectors as Rust (`fixtures/lan-crypto-vectors.json`).
- Signing means no one without `K_d` reads data routes or presses, and nothing can be replayed.
  It does not hide or protect what the PC sends back: answers and the stream are plain text.

## What a paired device sees

- `GET /` and the exact files of the paired page (from Vite's `remote-manifest.json`; no prefix
  routes, no path joining).
- `GET /api/events`: the display's events, at most 5 frames a second, a keep-alive every second.
  A stream whose page sent no signed request for 90 s is dropped.
- `POST /api/c/<name>` for `REMOTE_SERVED` only: `telemetry_status`, `telemetry_missions`,
  `telemetry_mission_cooldowns`, `telemetry_sessions`, `telemetry_usage`, `telemetry_history`,
  `telemetry_control_states`; built by allowlist or scrubbed (every `path` and `giver` emptied,
  error texts replaced; an open contract's `map`, its place, taken out). `POST /api/me`: its name and whether its actions are ready.
- **Screens**, only while the device's own **Screens on this device** switch is on (asked at
  pairing, ticked; off for a device paired before 2.0; read at every request, `403 screens_off`):
  `POST /api/c/cockpit_screens` (the user's own screens by name, then the one it opens, rebuilt
  from a list of field names) at most 4 a second, and `POST /api/c/cockpit_signals` (the values
  the open screen reads) at most 20 a second, else `429` (room for the two event streams, so two
  windows, a device may have). Held back there: CrimeStat and its
  alerts, places, jurisdiction changes and the last log event, log watches and the words around
  them, everything of identity class; of that only `nav.*` (where the player is) is served, while the
  Navigation plugin's **Show my position on paired devices** is on. Served: armistice and monitored-space readings. Not
  offered: a pack's screens. Nothing here writes; keys press through the section below. Details:
  [the spec](plans/specs/telemetry-lan-view.md#screens-on-devices). The switch takes nothing away
  from what the other routes serve.
- **Fill this screen** (`offersFill`, `lib/remote/screens.ts`): a window at least 1200 px wide and
  lying down, screens on, none ever opened on the device: the Cockpit page offers *Full dashboard*.
  Never opened by itself; "Not now" is kept in the device's storage. Nothing goes to the PC.
- **The cockpit screen the PC sets for a device** (`lan_device_screen { id, screen }`, `null`: the
  device chooses; the PC's main window only). Saved with the device as `screen`, with a number,
  `screen_rev`, that goes up each time, the same screen again included. `POST /api/me` then carries
  `screen: {id, rev}`, only while that device's screens are on, and only its own. An open page gets
  an empty `me` event on its stream and asks at once; else at its next turn (4 s) or when it comes
  back. The page follows a number it has not seen once (`ScreenChoice`, `lib/remote/screens.ts`):
  after that Back or another pick there stands until the PC sets one again. It keeps the open
  screen, the last one and the number followed in the window's own storage, then the device's
  (`lib/remote/windowStore.ts`), so a refresh changes nothing and two windows of one device each
  keep their screen; both follow the PC's choice.
  Refused: a screen no device can open (gone, or a pack's) and a device whose screens are off. A
  screen deleted later is `404 no_screen`: the page goes to its list and says so. In
  `lan-devices.json` a missing field reads as "the device chooses" and so does a value that is no
  screen id.
- While a device's stream is open, LAN view holds the live stream by the bridge's rule, so it
  runs with the Live page closed; it is let go 10 s after the last device's stream closes.
- **Never served:** the telemetry passphrase; any file path; wallet balance and player name;
  People and Game.log handles; a contract's giver and `actor.state.tracked_contract`;
  recordings, settings, Activity, alert settings; Start, Stop, Record, replay; holds, repeats,
  macros; dangerous actions; every `lan_*` command and every other command (`404`). Contract
  titles and the rest of the frame (ship, seat, shard) are served as the game sends them; a
  title can name another player.

## Game actions from a device

Only through `POST /api/c/telemetry_actions` (the list) and `/api/c/telemetry_trigger` (one
press; the body is `{"action"}` and nothing else, so no hold, repeat or confirmation). After the
signature and the body, `lan/actions.rs` checks in this order:

1. The device's limits: 4 presses a second (in-flight refusals count) and one in flight (`429`).
2. The device and its session read again just before the press (removed or ended: `401`).
3. **The three gates** (`actions::readiness`, at every press; any one off is
   `403 actions_off` with the reason):
   - **the device's own "Allow actions"** (`lan-devices.json` `allow_actions`): `device_off`;
   - **the app's "Allow game actions"** (`telemetry_triggers_active`): `game_actions_off`;
   - **a live stream connected to a running game** (`TelemetryHost::game_running`, not a
     replay): `not_running`.
4. A PC-only action: `403 pc_only`.
5. The Actions tab's own gate (`telemetry_lan_press` -> `TelemetryHost::trigger`, unconfirmed):
   the game's list, one press per action in flight from any client, the 1 s debounce.

"Allow actions" is off when a device pairs and is turned on only on the PC, in the device list,
after "Allow actions from <name>?". No device route changes it.

**PC-only actions** are the static `DANGEROUS` table in `crates/starorg-telemetry/src/trigger.rs`:
`v_self_destruct`, `v_eject`, `v_emergency_exit`, `v_power_set_off`, `v_power_toggle`,
`v_power_set_thrusters_off`, `v_power_toggle_thrusters`, `v_toggle_qdrive_engagement`,
`v_jettison_volatile_cargo`. They are left out of the device's list and named in `pc_only` (the
page shows them under "Pressed on the PC only"); a press of one is refused by the same predicate
(`is_pc_only`). The shared gate is called unconfirmed, so it refuses them too. The bridge's
per-action approvals do not apply to LAN view.

A press that reaches the game is one Activity line, `LAN view: <device> pressed <action>:
<answer>`. Refused presses: the first in 10 s per device is written, the rest counted in one line.

## Limits

| What | Limit |
|---|---|
| Connections, all / per peer address | 32 / 8 (more: `503`, sent off the accept thread, at most 16 at once) |
| Event streams, all / per device | 8 / 2 (per device: `429 too_many_streams`) |
| Sessions per device | 3 (a new one replaces the oldest without a stream) |
| Head / command body / pairing and session body | 16 KiB / 16 KiB / 1 KiB |
| Timeouts | 10 s per read, per write and for the whole request |
| Failed proofs or MACs, refused pairing steps | 10 a minute per address, then `429` for 60 s with `Retry-After` |
| Presses | 4 a second and one in flight per device |

Guard refusals (cross-site, wrong `Origin` or `Host`, wrong content type, no or too long a body)
do not count toward the block: any web page on a paired phone can cause them.

## Transport

- Plain HTTP/1.1 on `std::net`, one thread per connection, **no TLS**; every answer closes its
  connection.
- **Guard:** `Host` exactly `<bind ip>:<port>` (no names: stops DNS rebinding); `Origin`, when
  sent, exactly `http://<bind ip>:<port>`, and every POST must send it; `Sec-Fetch-Site`, when
  sent, `same-origin` or `none`. A refusal is `403 not_allowed_origin`. No CORS header.
- **Every answer** carries `Content-Security-Policy: default-src 'none'; script-src 'self';
  style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self'; media-src data:; connect-src 'self';
  base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, `X-Content-Type-Options:
  nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy: same-origin`.
- **Protects against:** the internet; unpaired devices (pairing page only); web pages in a
  browser on the PC or the phone (no cookie, `Origin` and JSON required); replays; a device
  allowing itself actions.
- **Does not protect against:** anyone watching the network reading the telemetry; anyone
  changing traffic altering the page and, on a device with actions allowed, pressing
  non-dangerous actions (each still in Activity); an offline guess of the typed code from a
  recorded pairing (the QR avoids it); a host on another network with the same address and port
  reading the stored key if the page is opened there. Use it only on a home network you trust.

## Removing a device

- In the device list: **Remove**, or **Remove all** (after a confirmation: every device must pair
  again and the master secret is deleted; a new one is made at the next pairing).
- Remove, or turning **Allow actions** off, ends that device's sessions and closes its event
  streams at once. Its next request is `401`; a press already on its way is checked again just
  before the game. A revoke or a Remove stays in effect in memory even when `lan-devices.json`
  cannot be written. A Remove that could not be saved says so beside the device list ("Removed
  for now; the list could not be saved, so it returns after a restart"), writes a warning line
  to Activity, and is saved by the next write of the list. The page shows "Removed on the PC"
  with a way back to pairing.
- Activity: `LAN view: paired <name>` (with `(screens on)`), `removed <name>`, `removed all devices (N) and replaced
  the pairing secret`, renames, each change of the actions or screens switch, and
  `cockpit screen set for <name>` / `<name> chooses its cockpit screen`.

## Not verified

From the spec's list; nothing in the code changes it:

- No real phone or tablet has opened the page; no LAN address was bound outside unit tests.
- The Windows firewall prompt, Linux default-deny firewalls and the Store package's firewall
  rule after an update.
- Mobile Safari and Chrome: streaming `fetch`, `localStorage` on plain HTTP, real sizes.
- Actions from a device were pressed only against the mock backend, never the real game.
- Page load time (about 600 KB, uncompressed) on slow Wi-Fi.
