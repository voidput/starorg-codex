---
title: "LAN view: Live telemetry on your own phone or tablet"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# LAN view: Live telemetry on your own phone or tablet

**Not available in any shipped build yet.** The app crate's `lan` cargo feature
(`crate::lan::LAN_AVAILABLE`) is off in `default` and in every release build: without it the host
never opens a socket, never reads the device file or the keyring entry, `lan_status` answers
`available: false`, every other `lan_*` command fails with `not-implemented`, and the window
shows no LAN control. Tests reach a server only on `127.0.0.1`, through the `test-loopback`
feature of `crates/starorg-lan`, which only the app crate's dev-dependency turns on.

## Scope and fixed decisions

- Shows the telemetry display's pages (Cockpit, Missions, Session) on the player's own phone or
  tablet, in its browser, on the same home network. No app to install on the device.
- Off by default. The switch, the address and the port live in `config.toml` `[lan]`
  (`starorg_core::config::LanPrefs`; port 8766 by default). No secret and no device in that file.
- Every device is paired on purpose: the player opens a pairing window on the PC, the device
  proves it saw the QR code or the typed code, and the player accepts it on the PC after
  comparing a 4-digit check number. Each device can be removed alone; "Remove all" also
  replaces the one secret every device key comes from.
- View only by default. A per-device "Allow actions" switch exists in the device list (stage 5);
  in this version it cannot be turned on and `telemetry_trigger` has no route.
- The remote page is the display window's pages (`DisplayShell.svelte`) with a pairing screen in
  front; it has no window controls, no Start, no settings and plays no alert.

## When it listens

All of these at once (`crate::lan::want`): the `[lan]` switch is on; Live telemetry is on; an
address is picked; the port is one Settings accepts (`lan_port_problem`: 1024 or above, not the
game's telemetry port, not the bridge's port). It stops when any of them goes, and when the app
quits (`TelemetryHost::shutdown`). A port in use is an error, never another port. Activity gets
"LAN view: listening (port N)", "stopped", "not started: <reason>" lines: never an address.

## Bind rules (implemented and unit-tested now; no shipped build can reach them)

- `starorg_lan::bind_allowed`: a private IPv4 address only (10/8, 172.16/12, 192.168/16).
  Refused: `0.0.0.0`, loopback, link-local, shared address space (100.64/10), any public
  address, every IPv6 address.
- `starorg_lan::peer_allowed`: answers peers in the private ranges only (loopback only while
  bound to loopback in tests).
- Host must be exactly `<ip>:<port>`; Origin, when sent, exactly `http://<ip>:<port>`; a POST
  needs an Origin and `application/json`; `Sec-Fetch-Site` other than `same-origin`/`none` is
  refused; no CORS; `OPTIONS` answers 405.
- Every answer, the event stream included, carries `Content-Security-Policy: default-src
  'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self';
  connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `Cross-Origin-Resource-Policy: same-origin`.
- Limits: 32 connections, 8 per peer, 8 streams, 2 streams and 2 sessions per device, 8
  devices, 16 KiB heads and command bodies, 1 KiB pairing bodies, 10 s read and write timeouts.

## Routes

| Route | Who | What |
|---|---|---|
| `GET /` and the paired page's files | anyone on the LAN | `remote.html` and the exact files of its entry in Vite's `remote-manifest.json` (`lan/assets.rs`): no prefix route, no path joining, the window's own chunks are not served |
| `POST /api/pair`, `/api/pair/wait` | a device during the pairing window | constant `403 {"error":"pairing_refused"}` for every refusal |
| `POST /api/session` | a paired device | opens a session |
| `GET /api/events` | signed | the window's telemetry events through `remote_event`, at most 5 frames a second, a comment line every second |
| `POST /api/c/<name>` | signed | the read-only views in `REMOTE_SERVED` |

Anything else is `404`. Every refused signed request is `401 {"error":"unauthorized"}`; 10
failures a minute from one address give `429` with `Retry-After: 60` for 60 s.

## Pairing protocol

- A window opens only from the PC: 120 s, one device; closed after 5 bad proofs, or 3 from one
  address. The PC shows `http://<ip>:<port>/#q=<S>` (`S` = 16 random bytes, base64url; the
  fragment never leaves the device's browser and the page removes it from the address bar) and
  a code `C` of 8 symbols from `23456789ABCDEFGHJKMNPQRSTUVWXYZ`, shown `XXXX-XXXX` (about 40
  bits). The typed code is stretched: `x1 = HMAC(C, "codex-lan/v1/code")`,
  `x(i+1) = HMAC(C, x(i))`, 10 000 rounds.
- `P` = `S` or the stretched `C`. Steps:
  1. device: `POST /api/pair {nonce, name, via, proof = HMAC(P, "pair|nonce|name")}`;
  2. PC: `{request, server_nonce}`; both sides show `check = u32be(HMAC(P, "check|nonce|server_nonce")[0..4]) % 10000`;
  3. the PC asks "<name> asks to pair, check number NNNN" with Accept / Decline;
  4. device polls `POST /api/pair/wait {request}`; on Accept it gets `{device, wrap, tag}` once:
     `wrap = K_d XOR HMAC(P, "wrap|nonce|server_nonce|device")`, `tag = HMAC(K_d, "tag|device")`.
- Keys: one master secret `M` (32 bytes from the OS random source) in the keyring
  (`tokens::Slot::LanMaster`, an owner-only file without a keyring);
  `K_d = HMAC(M, "codex-lan/v1/device|" + id)`, never stored on the PC. The device list is
  `lan-devices.json` in the config folder, owner-only: id, name, times, `allow_actions`,
  `paired_by`. No secret and no address at rest.

## Request signing

- `POST /api/session {device, nonce, mac = HMAC(K_d, "open|" + nonce)}` -> `{sid,
  server_nonce}`; `K_s = HMAC(K_d, "session|nonce|server_nonce")`. Memory only, 10 idle minutes.
- `Authorization: CodexLan sid=<sid>,n=<n>,mac=<hex>`,
  `mac = HMAC(K_s, "v1\n" + METHOD + "\n" + path + "\n" + sid + "\n" + n + "\n" + hex(sha256(body)))`,
  `n` strictly increasing per session (the page sends one request at a time). Constant-time
  compare; the parser reads at most 256 bytes and refuses duplicates and unknown fields.
- Removing a device ends its sessions and streams at once.
- HMAC-SHA256 is `sha2` in Rust and hand-written TypeScript on the page (plain HTTP has no
  `crypto.subtle`); both are checked against FIPS 180-4 / RFC 4231 vectors and the shared
  fixture `fixtures/lan-crypto-vectors.json`.

## Served and not served

Served (`lan/project.rs` `REMOTE_SERVED`): `telemetry_status`, `telemetry_missions`,
`telemetry_mission_cooldowns`, `telemetry_sessions`, `telemetry_usage`, `telemetry_history`,
`telemetry_control_states`, and the event stream. Each answer is built by allowlist
(`remote_status`, `remote_event`) or scrubbed (`scrub`: every `path` emptied, every `error`
text replaced).

Never served: the game telemetry passphrase; any file path (USER.cfg, recordings, history files,
the schema's origin, install folders: installs get opaque ids); the wallet balance and the
player's name (`bridge::MASKED`); People and every handle; recording names; the launcher's
variables; the loopback endpoint; settings, Activity, alerts settings; start, stop, record,
replay control; game actions; every command not in the served list (`REMOTE_NEVER` names the
dangerous ones). The page refuses unserved commands before sending (`lib/remote/transport.ts`).

Served as the game sends them, like the bridge: the rest of `frame.raw` (ship name, seat,
mission and shard keys), the Game.log view without People, the session's wallet changes and
payouts in the missions view (no balance).

## Threat table (home LAN)

| Attacker | Wants | Answer |
|---|---|---|
| Unpaired device or guest on the LAN | view, press, pair | Sees only the pairing page; every data route needs a valid MAC; pairing is closed unless the player opened it and accepts on the PC |
| Passive sniffer on the same Wi-Fi | steal a credential | Device keys never cross the network on the QR path; requests carry a counter, so a captured request cannot be sent again. The telemetry itself is readable (residual) |
| Active tamperer | inject script, change values | Not prevented by plain HTTP (residual) |
| Web page in a browser on the paired device | ride the pairing | No cookie or ambient credential; the key is in the page origin's storage; Origin and JSON required; no CORS |
| Web page in a browser on the PC | reach the server | Same checks; that browser holds no key; pairing closed by default and limited |
| DNS rebinding | read through its own name | Host must be the exact address; the attacker's origin has no key |
| Internet | reach it | Private-address bind and peers only; no port mapping, relay or cloud |

## Residual risk, in plain words

The connection between the PC and the device is plain HTTP: it is not encrypted. Anyone who can
watch traffic on your network can see the telemetry shown on your device. They cannot pair or
use the device's access just by watching. Someone who can change traffic on your network could
change what the page shows or what it does. Use LAN view only on a home network you trust,
never on public or shared Wi-Fi. With the typed code (not the QR), someone who recorded the
pairing could try every code offline; scanning the QR is safer.

## Terms check (facts for the owner; no legal conclusion)

| Term (short form) | What the design does |
|---|---|
| Free only | No paid gate, no account; the same MIT app |
| Unofficial marking | The pairing page carries the same unofficial fan project line as `README.md` |
| Only player-initiated actions | No actions over the LAN in this version; stage 5 would allow one tap per press on a paired device, through the same gate, logged |
| Telemetry stays on the player's device; no pooling | Data leaves the PC only to devices the player paired, on the same private network; no cloud, relay, account or analytics; one PC serves one player's stream; the device keeps only its key and page choice |

"On the player's device" is read here as "the player's own devices at home". That is an
interpretation for the owner to weigh.

## Not verified

- No real phone or tablet has opened the page; no LAN address has been bound outside unit tests
  (no build can). Firewall prompts (Windows), default-deny firewalls (Linux) and the Store
  package's firewall rule after an update are untested.
- Safari and Chrome on phones: streaming `fetch` bodies, `localStorage` on a plain-HTTP origin,
  and the page's look at real sizes (renders are headless Chromium).
- The remote page's closure includes the in-browser mock chunk (synthetic data only), because
  the shared client lazy-loads it; the page never runs it (it sets its transport first).

## Sentences that must change before stage 4 ships (not edited in this run)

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
   Not done in stage 3: the background stream while only LAN view is on (`telemetry_lan_sync`
   follows the switches, but the stream still runs only while a window or the bridge wants it).
4. Not started: interface picker, QR code, device list UI, Live-page chip, rail text, firewall
   texts, turning the `lan` feature on (needs the owner's yes and two small dependencies).
5. Not started: actions opt-in.
6. Not started: user docs and real-device checks.
