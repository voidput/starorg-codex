---
title: "Plugin sandbox (2.3): WebAssembly plugins, first for the relay"
tags: [docs, plans, specs]
status: active
updated: 2026-12-28
---

# Plugin sandbox (2.3): WebAssembly plugins, first for the relay

Phase P5 ("tier 3") of [the 2.x framework](v2-plugin-framework.md), cut down to what carries
**one** plugin in 2.3: the telemetry relay, which leaves the app and is installed from GitHub
([relay plugin](relay-plugin.md)). Nothing here is built yet.

Owner's decisions (2026-12-25, final): the relay is no built-in plugin in 2.3; the sandbox is
built first and the relay is put on it; development is in a private repository with a public
mirror the app installs from; the five team parts (party, fleet, my squad, called target, need
help) stay in the app and stay empty until the plugin is installed; all relay networking, sign-in and sharing code
leaves the app (how far a sandbox can meet that is in section 18 and Open 1). Standing: the owner
ships the relay while section 5 of the game maker's developer terms is unresolved, and must be able to turn it off, also for people who already installed it.

**How to read the evidence.** "Checked" means read in this worktree on 2026-12-25 (file and line
given). "Research" means measured or looked up by the research pass of the same day and **not
repeated here**: versions, sizes, timings, licences, advisories, Store policy text and GitHub
behaviour are all research unless a file and line is given. Numbers marked "proposal" are choices
of this spec, not measured.

Reviewed on 2026-12-25 (security, and fit with the code); the findings are worked in.

**Brought up to date on 2026-12-28** against `origin/main` at `6cb41160` (2.1.0 released, the 2.2
work merged): room ids and close 4409, the room check with its two GET requests, the question
before rejoining and the leave clock (`app/src-tauri/src/relay/session.rs`), squads and the My
squad part, ten built-ins. Every file and line below was read again that day; what was added is
marked **(12-28)** where it changes a rule. A second pass the same day (four reviewers and four
refuters with a fresh context, 36 findings, none refuted) is worked in as well: what ends
sharing, the lock after a final close, who reads the room id, the gate on the session, and the
phases. Research items were not repeated. Not yet on `main`:
the Need help key's reasons (`local/2.3`: `8a4652ab`, `fb990152`, `dce96ed4`), which add a closed
list of seven host-worded reasons and are host code in the slot.

## 1. Objective and scope

In scope for 2.3

- One WebAssembly engine in the app, behind one crate, with hard limits on time and memory.
- One engine-neutral interface: events in, actions out, no host function a plugin can call.
- The capabilities the relay needs, each enforced in the host: filtered data, one user-typed
  network address, sign-in through the browser, secrets, timers, status, typed team input.
- Package format, signature, install from one official index, update review, uninstall.
- A block list ("stop list") that reaches installed copies.
- Tests with hostile plugins and hostile packages.

Not in 2.3 (waits; nothing here blocks it)

- Plugins by third parties, "add a repository", author keys, grant prompts per capability class.
- Catalogue signals, `hid`, `storage` and named-host `net` for sandboxed plugins.
- The SDK repository, the `starorg-plugin` CLI, templates, a generated interface file.
- Loading an unsigned package in a release build.
- Any plugin-drawn UI.

Never: native third-party code; a plugin that writes to the game install or rides the app updater
(threat model R9).

## 2. Facts this rests on

Checked in this worktree

| Fact | Where |
|---|---|
| A plugin context offers signals, a publisher, dependency state, report, log, bool and choice options and a key-value store. No network, secret, timer, browser, status or team call | `crates/starorg-plugin-api/src/plugin.rs:66-86` |
| `register_builtin` is the only way into the registry; the reserved prefix `tools.starorg.` is refused for any other origin | `crates/starorg-plugin-host/src/registry.rs:16`, `:187`; anything loaded is third party whatever it claims (`:41-49`) |
| `net-user-address` is a built-in-only capability | `crates/starorg-plugin-api/src/manifest.rs` (`Trusted::NetUserAddress`, `:252`); `app/src-tauri/src/plugins/relay/plugin.toml:20-26` |
| Settings parse as bool, int, string, enum and port; the comment says the form renderer comes later | `manifest.rs:405`, `:1096-1126` |
| The availability reasons are `NotInThisBuild`, `StoreBuild`, `Platform`, `Provider`. Availability is read **once per process**; `readiness()` is asked again on every pass, and `Blocked(Reason)` there stops a running plugin and shows as `Waiting` with that reason | `crates/starorg-plugin-api/src/state.rs:65-70`; `plugin.rs:27-38`; `crates/starorg-plugin-host/src/reconcile.rs:294` |
| The app can ask for a pass when a plugin's conditions change | `Host::refresh`, `Host::nudger` (`crates/starorg-plugin-host/src/host.rs:530`, `:537`) |
| A changed relay, room, name in the room or room password, a group turned off and See my team turned off already stop the publisher before the save waits | `moves_or_narrows`, `app/src-tauri/src/relay.rs:981-1006` |
| The relay crate links Tokio `net`, a WebSocket client on the OS TLS stack, a blocking HTTPS client and OS random numbers | `crates/starorg-relay/Cargo.toml`, `[dependencies]` |
| The relay's timings and size caps | `crates/starorg-relay/src/publisher.rs:52-76` |
| A live stream hands the relay the **raw** frame today | `app/src-tauri/src/telemetry.rs:118-131` (`RelayFeed::Frame`) |
| `team.rs` takes its clock from Tokio | `crates/starorg-relay/src/team.rs:42` |
| Toolchain 1.99.0; declared `rust-version = "1.94"`; `unsafe_code = "forbid"` | `rust-toolchain.toml`; `Cargo.toml:10`, `:77` |
| `minisign-verify` 0.3.0 and `zip` 9.10.0 are already in the lock file (through the updater), neither as a direct dependency; no WebAssembly engine is | `Cargo.lock:2690`, `:7227` |
| Patch repos: 6 h check, 30 min retry, pinned numeric repo id, no redirect followed, a path list of `patch-repo.toml` and `patches/<stem>` | `crates/starorg-core/src/source/patch_repo.rs:59-76`, `:397`; `crates/starorg-net/src/patch_repos.rs:76`, `:169` |
| The built-in count is pinned at 10 by a test (settings backup and Dumper's Repo came in 2.2); every built-in states its `party` | `app/src-tauri/src/plugins/mod.rs:266`, `:270-281`, `:286` |
| **(12-28)** Besides the WebSocket and the two POSTs the relay code sends `GET /rooms` with the bearer token (8 s, 256 KiB, `Retry-After` up to 600 s, 404 means an older relay) and `GET /healthz` with no token | `crates/starorg-relay/src/rooms.rs:146-180`; `signin.rs:506-518` |
| **(12-28)** A relay with the `room_id` cap names the room in `welcome`; the app keeps that id and sends it in the next `hello`; close 4409 ("another room has this name now") shows a fixed text, not the relay's. After 1008, 4401, 4403 and 4409 the publisher does not reconnect until Try again or a new token; today the app's own renewal counts as a new token (`publisher.rs:907-912`, `:947-995`) | `protocol.rs:153-164`, `:216-247`; `publisher.rs:910`, `:986-995`; `rooms.rs:28-29`; `app/src-tauri/src/relay/session.rs:720-761` |
| **(12-28)** The app starts and stops sharing without a press: at launch it settles the last room ("Ask" or "Reconnect by myself"), and a clock leaves the room some minutes after the game closed. "Reconnect by myself" writes sharing back on with its consent from `[relay] resume` (`restored`, `:887-897`) | `app/src-tauri/src/relay/session.rs:40-87`, `:220-280`, `:269-273`, `:824-843` |
| **(12-28)** The team has squads: 32 held, 16 shown, 128 seats, names of 40 characters, five types, a parent, one lead a squad | `crates/starorg-relay/src/team.rs:28-40`, `:147-149`, `:164-195`, `:228-230` |
| **(12-28)** `screen` is refused for anything loaded, with its own errors | `crates/starorg-plugin-host/src/registry.rs:80-91`, `:278-291` |

Research, not repeated here (the claims this design depends on most)

- wasmi 2.0.6 (MIT/Apache-2.0, minimum Rust 1.86) passed this repository's `deny.toml` with no
  new exception (`deny.toml` has changed since; S2 runs it again); it added about 1.6 MB to a stripped Linux binary and 7 new crate names.
- A 17 KB JSON frame took about 1.2 ms per call in wasmi; plugin work here is one call a second.
- An endless loop was stopped at a 250 ms limit by fuel slices plus a clock check; a 64 MiB memory
  cap held; a looping start function, a 4 GiB memory, a huge table and endless recursion were
  refused or stopped with the host alive.
- wasmi charges fuel for lazy translation: one 6 MB function asked for 42 million fuel at once.
- wasmi has no component model, one main maintainer, no stated support period, and 2.0.0 to
  2.0.2 are yanked.
- The relay's pure files (address, filter, groups, link, secret, protocol, team) passed `cargo
  check` for `wasm32-unknown-unknown` with one line changed; the full crate does not. Not tried
  again with squads and `rooms.rs`; R1 does it first.

## 3. Engine choice

**wasmi, pinned exactly (`=2.0.6` at the time of the research), `default-features = false`,
features `std`, `stable`, `validate`, `auto-dispatch`. Plain core modules, no components.**
Named fallback: wasmtime 48 LTS (`=48.0.12` in the research).

Why

- The work is small and the engine is a cost every user pays: about 1.6 MB against 13.5 MB,
  7 new crate names against 43, about 10 s of build against 70 s (research).
- It generates no machine code, so the Store package raises no JIT question.
- Both engines stopped every hostile guest that was tried (research; resource abuse only).

What it costs, and what the design does about it

| Cost | Answer in this spec |
|---|---|
| No component model, no WIT | The interface is engine-neutral (section 4): four exports, no import, JSON. `wit/` in [the repo structure](v2-plugin-repo-structure.md) section 4 becomes a fixtures folder, which that spec allows for |
| One maintainer, no LTS, young 2.x | The engine sits behind one crate (`starorg-plugin-wasm`) and one trait. A swap to wasmtime is a change in that crate; published plugins keep working if the interface holds. **Not verified**: no module was run unchanged on both engines |
| An advisory needs a quick app release | The engine is listed in the advisory check that blocks releases (`cargo deny`), and the stop list (section 14) can stop a plugin without a release |
| The next wasmi release raises its minimum Rust to 1.95 (research) | Raise `rust-version` in `Cargo.toml:10` in the same PR that bumps the engine |

Rules for the engine crate (all tested, section 16)

1. Only `.wasm` bytes that the engine validates are accepted. Precompiled code is never accepted.
2. Feature set: the WebAssembly proposals a stable Rust `wasm32-unknown-unknown` build emits and
   nothing else; `simd`, threads, 64-bit memory and multiple memories are off. The exact list is
   fixed in task S2 by building the relay guest and refusing what it does not need.
3. `Config::enforced_limits` is set (the default is no limits) and fuel metering is on.
4. `StoreLimits`: one instance, one memory, one table, with the caps of section 7.
5. Fuel is given before instantiation, because a start function can loop.
6. Every guest call runs with `call_resumable` in fuel slices; between slices the host checks a
   wall-clock deadline and the plugin's stop flag. wasmi has no epoch timer.
7. A resume that asks for more fuel than the cap in one step is a trap (the large-function case).

## 4. Host interface

One rule decides the shape: **a sandboxed plugin calls nothing.** It is handed events and
answers with a list of actions. The host does every piece of I/O, checks every action against
the grant, and can drop any of them. There are no host functions, so a module that declares any
import is refused at load.

This is narrower than "host functions per capability" in the framework spec, section 4, and it is
what makes the engine replaceable. Host functions can be added later as a minor of api `"1"`.

**Guest target**: `wasm32-unknown-unknown`. No WASI.

**Exports a plugin must have, and no others are called**

| Export | Signature | Meaning |
|---|---|---|
| `memory` | linear memory | the only memory |
| `so_alloc` | `(len: i32) -> i32` | room for `len` bytes the host will write; 0 means refused |
| `so_free` | `(ptr: i32, len: i32)` | give back a block from `so_alloc` or an answer |
| `so_event` | `(head: i32, head_len: i32, body: i32, body_len: i32) -> i64` | handle one event; the result is `ptr << 32 \| len` of the answer, a JSON array of actions, or 0 for none |

- `head` is a small JSON object: `{"v":1,"t":"<type>","now_ms":<wall clock>,"mono_ms":<rising>, ...}`.
- `body` is raw UTF-8 for the three events that carry bulk text (`ws_text`, `http`, and the
  filtered `frame`), so a 4 MiB message is not escaped into a JSON string. Empty otherwise.
- Time and random numbers arrive in events. A guest has no clock of its own: on this target
  `std::time::Instant::now()` is expected to fail at run time (**not verified**; nothing was
  linked or run), so plugin code takes time as a number from the event.
- One call at a time, one thread per plugin, a fresh instance for every start. Of what a plugin
  wrote, only the stored token survives a stop, accepted only when the relay just issued it. The
  room id survives too, but the host reads it off the socket itself (section 9); the plugin
  cannot set it.

**Modes.** The host works the mode out, gives it in `start`, and never changes it for a running
instance.

| Mode | When | The plugin gets | The plugin may send |
|---|---|---|---|
| `publish` | Sharing on, at least one group on, a live game stream | the `shared` events | `ws_send` within the caps |
| `publish_receive` | the same, and See my team on | the `shared` events, larger inbound messages | the same |
| `view` | See my team on, not sharing, a live game stream | no `shared` event | **one** `ws_send` a connection (the hello), at most 8 KiB (p) |
| `idle` | anything else | no `shared` event | nothing: `ws_open` is refused |

**Restart instead of trust.** The host does not rely on a plugin to forget. These end the
instance: the host closes the socket, drops queued actions and the instance's memory, empties the
team, then starts a fresh instance (if the plugin may still run):

- any change of mode: Start or Stop sharing, See my team on or off, the last group turned off,
  the game stream starting or ending;
- **(12-28)** a stop or start the host makes itself: the leave clock running out after the game
  closed, the launch settle, the rejoin when the game comes back, the answer to "Reconnect to the
  last room?" (section 11);
- **(12-28)** a final close (1008, 4401, 4403, 4409): the fresh instance may sign in and renew,
  and its `ws_open` is refused while the lock of section 9 holds;
- any group turned off;
- a changed address, room, name in the room or room password;
- a pasted token, a new browser sign-in while connected, Sign out, Remove saved sign-in;
- Try again.

A group turned on while another already sends needs no restart. The plugin's own renewal of the
token does not either. A restart that only adds something waits for a pending browser sign-in to
end; one that takes something away does not wait, and the page says "Sign-in was interrupted.
Sign in again." The relay removes a member's data when its connection closes (`docs/protocol.md`
in `sc-tel-relay`, line 145), so nothing of a group turned off stays there.

**Events (host to plugin).** A plugin receives only the events of capabilities it holds.

| Event | Capability | Carries |
|---|---|---|
| `start` | always | `mode`, `settings` (with `room_id`, the id last accepted for this address and room, or none), the plugin's secrets for the current address, 32 random bytes, app version and api |
| `stop` | always | a reason code; the instance is dropped after the answer |
| `timer` | always | the timer's slot number |
| `frame`, `signals`, `session` | `shared` | the filtered JSON, or nothing when the group is off (section 8) |
| `help` | `shared` with `help` | on or off, place, system, seconds left |
| `ws_open`, `ws_text`, `ws_closed` | `user_origin` with `ws` | text; close code and a cleaned reason of at most 120 characters |
| `http`, `http_failed` | `user_origin` with `auth` | the request's number, status, body; or a failure class |
| `sign_in`, `sign_in_result` | `sign_in` | 32 random bytes on the user's click; then "done" or an error class. The host keeps the code |

**Actions (plugin to host).** An action without its capability is dropped and counted in the
audit list as a denial.

| Action | Capability | Host checks |
|---|---|---|
| `ws_open` | `user_origin` with `ws` | no argument: the host uses the saved address and the path `/ws`; refused in mode `idle`; held back until the reconnect floor (section 7); **(12-28)** refused while the final-close lock holds (section 9) |
| `ws_send {text}` | same | text only, size and rate caps; in mode `view` one a connection |
| `ws_close` | same | - |
| `http_post {id, route: "exchange", verifier}` | `user_origin` with `auth` | only while a sign-in waits for its exchange, once; `verifier` is 43 to 128 characters of `A-Za-z0-9-._~` and its S256 equals the challenge of this sign-in. The host adds the code and posts to `/auth/exchange` |
| `http_post {id, route: "refresh"}` | same | only with a stored token, which the host puts in the header; no body; posts to `/auth/refresh` |
| `sign_in_open {challenge}` | `sign_in` | once per `sign_in` event, within 120 s of it; `challenge` is exactly 43 base64url characters; the host adds the port and the state and opens `<address>/auth/login?...` itself |
| `secret_set {name: "token", value}` | `secrets` | the shape of a client token (three base64url parts, at most 4096 bytes, `crates/starorg-relay/src/secret.rs:112-140`), **and** the value stands in the last 200 answer to this instance's own `http_post` |
| `secret_delete {name: "token"}` | `secrets` | - |
| `timer_set {slot, after_ms}`, `timer_clear {slot}` | always | 8 slots, 50 ms to 15 min |
| `status {...}` | always | closed enum, section 11 |
| `team {...}` | `team` | section 10 |
| `help_ready {bool}` | `shared` with `help` | - |

A plugin has no free body, header, path or stored text. What it can still pass out besides
`ws_send` is the 43-character challenge, to the relay the user is signing in to, on the user's
click. The room id in `start` is the relay's, read by the host; there is no `room` action.

**Closed lists (fixed in S3, 12-28).** Derived from today's code (`Status` and its reason
texts in `publisher.rs`, `AuthError` in `signin.rs`, the restart causes above, the output types
of `team.rs`). The types are `starorg_plugin_api::wasm`; the fixtures in
`crates/starorg-plugin-api/fixtures/wasm-v1/` hold one of each. Every list is a closed enum in
snake_case: an unknown value refuses the message. The status lists are in section 11.

Wire shape: an event head is `{"v":1,"t":..,"now_ms":..,"mono_ms":..}` plus the event's fields
at the same level; an action is `{"t":..}` plus its fields. Unknown fields refuse the message.
So do a key given twice, `null` for a field (a `?` field is left out, never null), and an array
where an object is expected; arrays stand only at `members`, `fleet` and `squads` of `team`, and
inside the filtered `data`. The types' own `Deserialize` runs the same rules.
The fields:

| Event | Fields |
|---|---|
| `start` | `mode` (`publish`, `publish_receive`, `view`, `idle`), `settings {room, name?, room_id?}`, `secrets {token?, pass?, invite?}` (not both `pass` and `invite`), `random` (64 lowercase hex), `app_version`, `api` (`"1"`) |
| `stop` | `reason` |
| `timer` | `slot` (0 to 7) |
| `frame` | none; the filtered frame is the body, empty when the group is off |
| `signals`, `session` | `data?`, absent when the group is off |
| `help` | `on`, `place?`, `system?` (64 characters), `left_s` (0 to 300) |
| `ws_open` | none |
| `ws_text` | none; the message is the body (at most 4 MiB) |
| `ws_closed` | `code?` (1000 to 4999; absent: no close frame), `reason` (the host's cleaned text, 120 characters) |
| `http` | `id`, `status` (100 to 599); the answer is the body (at most 64 KiB) |
| `http_failed` | `id`, `class` |
| `sign_in` | `random` (64 lowercase hex) |
| `sign_in_result` | `result` (`done`, `failed`), `error` (with `failed` only, a host code below) |

| Action | Fields |
|---|---|
| `ws_open`, `ws_close` | none |
| `ws_send` | `text` |
| `http_post` | `id`, `route` (`exchange` with `verifier`, `refresh` without) |
| `sign_in_open` | `challenge` |
| `secret_set` | `name` (`token` only), `value` |
| `secret_delete` | `name` (`token` only) |
| `timer_set` | `slot`, `after_ms` |
| `timer_clear` | `slot` |
| `status` | section 11 |
| `team` | the team fields below, at the top level of the action |
| `help_ready` | `ready` |

`stop` reason

| Code | When |
|---|---|
| `mode_change` | Start or Stop sharing, See my team on or off, the last group off, the game stream starting or ending |
| `group_off` | a group turned off while another stays on |
| `host_session` | the leave clock, the launch settle, the rejoin when the game comes back, the answer to "Reconnect to the last room?" |
| `final_close` | the relay closed with 1008, 4401, 4403 or 4409 |
| `settings_change` | a changed address, room, name in the room or room password |
| `sign_in_change` | a pasted token, a new browser sign-in while connected, Sign out, Remove saved sign-in |
| `try_again` | Try again |
| `switched_off` | the plugin's switch off |
| `blocked` | the stop list blocks the package |
| `update` | an approved update |
| `uninstall` | removal |
| `app_exit` | the app closes |

A trap or a budget overrun gets no `stop`: the instance is not called again.

`http_failed` class (an answer with any status is an `http` event instead)

| Code | Meaning |
|---|---|
| `refused` | the host did not send it: no sign-in waits for its exchange, the exchange was asked for already, the verifier's S256 is not the challenge, or no token is stored |
| `network` | name lookup, connect or read failed |
| `timeout` | no answer within 20 s |
| `tls` | the secure connection failed |
| `too_big` | the answer is over 64 KiB |
| `redirect` | a redirect, never followed |
| `address_not_confirmed` | an answer in an address class the user has not confirmed (section 9) |
| `address_refused` | an unspecified or multicast answer, or one of the app's own ports |
| `rate_limited` | over the host's posts a minute |

Sign-in error (from `AuthError`). The browser half is the host's: those codes come only in
`sign_in_result` and a `status` that carries one is refused. The exchange and renewal half is
the plugin's: those it may report in `status` (section 11), and the host never sends them.

| Code | Whose | Today |
|---|---|---|
| `listen` | host | `Listen` |
| `timeout` | host | `Timeout` |
| `cancelled` | host | `Cancelled` (also: a restart interrupted the sign-in) |
| `denied` | host | `Denied` |
| `state_mismatch` | host | `StateMismatch` |
| `bad_callback` | host | `BadCallback` (also: a code outside its grammar) |
| `random` | host | `Random` |
| `invalid_params` | host | `InvalidParams` |
| `wrong_relay` | host | `WrongRelay` |
| `rejected` | plugin | `Rejected(code)`, without the relay's code |
| `login_required` | plugin | `LoginRequired` |
| `http` | plugin | `Http(status)`, without the number |
| `bad_response` | plugin | `BadResponse` |
| `network` | plugin | `Network(..)`, after an `http_failed` |

`team` field names (today's `Team`, `Member`, `Squad`, `Target`, `Help`, `Shared` and `Pulses`
of `team.rs`; `?` marks a field that may be absent). The names and enums are checked in S3; the
values are rebuilt and capped by S6 (section 10).

| Type | Fields |
|---|---|
| team | `link`, `me?`, `count`, `members[]`, `fleet[]` (indexes), `target?`, `squads[]`, `my_squad?`, `pulses` |
| member | `name`, `me`, `host`, `row`, `life?`, `life_age_s?`, `stale_s?`, `shared`, `ship_class?`, `ship?`, `hull?`, `shield?`, `fuel_h?`, `fuel_q?`, `health?`, `oxygen?`, `place?`, `system?`, `armistice?`, `help?`, `squad?`, `lead` |
| shared | `ship`, `pilot`, `flight`, `location` (all bool) |
| help | `age_s`, `left_s`, `place?`, `system?` |
| squad | `id`, `name`, `type`, `parent?`; no `depth` (the host works it out; one sent is an unknown field) |
| target | `id`, `status?`, `by?`, `age_s` |
| pulses | `downs`, `deads`, `helps` |

| Enum | Values |
|---|---|
| `link` (TeamLink) | `off`, `connecting`, `live`, `lost`, `unsupported` |
| `row` (Row) | `ship`, `foot`, `not_shared`, `waiting`, `stale`, `left` |
| `life` (Life) | `downed`, `down`, `dead` |
| `target.status` | `hostile`, `friendly`, `priority`, `neutral` |
| `squad.type` | `command`, `flight`, `ground`, `support`, `logistics`; on input anything else refuses the message (section 10's "an unknown enum value refuses the whole message"); the plugin reads the relay's unknown types as `flight` itself, as today's parser does |

The door (room password or invite) is written by the host only. The callback's `code` is
checked by the host: 1 to 512 characters (p) of `A-Za-z0-9-._~` (`wasm::valid_code`).

There is no log action. Every Activity line is written by the host from fixed texts
(section 11).

**Versioning.** The event and action shapes are Rust types in `starorg-plugin-api` (module
`wasm`) with golden JSON fixtures under `crates/starorg-plugin-api/fixtures/wasm-v1/`. The relay
repository carries a copy and a test that fails on drift. This replaces the generated interface
file of PR8 for 2.3.

## 5. Capabilities and grants

New manifest keys, a minor of api `"1"`:

```toml
[capabilities]
signal_sources = ["game"]                        # as today: never a replay, never the mock
shared      = ["frame", "signals", "session", "help"]   # filtered by the user's groups
user_origin = ["ws", "auth"]                     # the one address in the host's own field
sign_in     = true                               # browser and loopback callback, by a click
secrets     = ["token", "door"]                  # kept by the host, per plugin and address; the plugin may write only the token
team        = true                               # may hand the host a team to draw
```

Rules

1. **First-party only in 2.3.** All six keys are refused unless the package is signed by a
   compiled-in StarOrg plugin key (section 12). The parser knows them, so opening one to third
   parties later is a rule change, not a format change.
2. `frames`, `publish`, `screen` and `trusted` stay refused for anything not compiled in (threat
   model enforcement point 5; `screen` is R37, and its refusal in `registry.rs:278-291` is the
   pattern S8 follows). `shared` is a different capability from `frames = ["raw"]` on purpose:
   no grant reaches the raw frame.
3. **Grant at install.** The install dialog lists the capabilities in plain words (what data,
   to which address, that the relay's operator and the room can read it) and is the grant.
   `installed.toml` stores id, version, SHA-256 and the granted list (threat model R11). A new
   version starts with nothing until the user approves it (section 13).
4. A grant is not consent to share. The chain stays: install, plugin switch on, address and room,
   sign-in, groups, **Start sharing**. Each is the user's own step in host UI.
5. Audit list: grants, denials, traps and budget overruns, as ids and counts. Never a value,
   an address or a host name in diagnostics (threat model Open 9).

**As built (S8, 12-28)**, decided on the stricter reading where the rules above leave room:

- **The registry's form of rule 1** is "refused unless a first-party built-in": a plugin whose
  origin is not built in, or a built-in whose manifest says `party = "third"`, gets
  `SealError::FirstPartyOnly { id, key }`, one per key, as `screen` gets `NeverThirdParty`
  (`registry.rs`). Rule 1 says "signed by a compiled-in key"; the package is never registered in
  2.3, so the signature half of the rule is the slot's (S9), and the registry holds the origin
  half. A loaded plugin is third party whatever its manifest says, so `party` gives it nothing.
- **`signal_sources`** is one of the six but also an older key third-party plugins may use
  ([the host spec](v2-plugin-host.md) allows `replay` and `mock`). Settled: what is refused for
  a plugin that is not first-party built in is a list naming more than the game;
  `signal_sources = ["game"]` is the default written out and passes, as `screen = false` does.
  This tightens the host spec for loaded plugins. In a **package** a source other than the game
  is refused whatever the stub says (the comment "never a replay, never the mock" above).
- **Closed sets, strictly**: an unknown value, a value twice and an empty list (`shared = []`)
  are refused with the key's own rule (`Rule::Shared`, `UserOrigin`, `Secrets`); `sign_in` and
  `team` are `true` or `false` and break only `Rule::Type`; `false` is the same as leaving them
  out. `Rule::ALL` is 29 (was 26); `Trusted::ALL` stays 13, the six are keys of their own, not
  `trusted` names. No rule between keys (for example `sign_in` without `user_origin = ["auth"]`)
  is made at parse time; S9 decides whether the slot needs one.
- **The ceiling** (`starorg_plugin_api::within_ceiling(package, stub)`): another id is
  `OtherId`; `publish`, `frames`, `trusted`, `screen` or a source other than the game in a
  package is `NeverInAPackage(key)` even when the stub has it; then every capability and value
  must be within the stub's: `kind`, `depends` (`requires`, `optional`, `holds`), the signal ids
  the patterns expand to, `signal_sources`, `net`, `storage` (not larger), `actions`, `hid`
  (same vendor and usage page, reports a subset) and the five sandbox keys, else
  `AboveCeiling(key)`. `party` is ignored. The error names a key, never a value.
  `starorg_plugin_host::package::read_package_within` is `read_package` followed by this check
  (`PackageError::Ceiling`); `read_package` is unchanged.
- **Grants**: a first-party built-in with these keys shows each as a grant (`shared:frame`,
  `sign_in`, ...), so none is silent; no built-in has one in phase A.

**The slot.** 2.3 carries one plugin, so the app compiles in a **slot** for it instead of a
general loader: a manifest stub with the id `tools.starorg.relay`, registered like every
built-in, whose code is the sandbox runner. This is the stand-in pattern of
[the host spec](v2-plugin-host.md) section 12.

- "Not installed" and "blocked" change while the app runs, and availability is fixed for the
  process. So the slot is `Available` wherever it is compiled in, and `readiness()` answers
  `Blocked(Reason)` with the code `not_installed`, `blocked_by_starorg` or `list_too_old`.
  Install, uninstall and a stop-list change call `Host::refresh`. No change to the reconciler or
  to `state.rs`. `Unavailable(StoreBuild)` stays for the constant of section 15.
- The Plugins row reads the package state (none, installed, blocked) from the slot, not from the
  plugin state, because a plugin that is switched off reads `Off` whatever its readiness is. With
  no package the row has **Install** in place of the switch; uninstall switches the slot off.
- The row and the page say **"Installed plugin (sandboxed)"**, the package's version, its id and
  the first 12 characters of its SHA-256 (threat model R12). They come from `installed.toml`; the
  stub manifest is `&'static str` and gives only the name and the ceiling.
- The stub's capability list is the **ceiling**. A package whose manifest asks for more, or has
  another id, is refused.
- The registry stays sealed at start with the same ids in every build, the count stays 10, and
  the id the window and the saved settings refer to does not change.
- **Party (12-28).** The stub states `party = "first"` like the built-in it replaces
  (`plugins/relay/plugin.toml:12`), so the row stays in the group "StarOrg". The rule "anything
  loaded is third party whatever it claims" (`registry.rs:41-49`) is not touched: the package is
  never registered, it runs inside the slot. A `party` key in a package's manifest is ignored.
  The general loader will have to decide this for a signed `tools.starorg.` package; not in 2.3.
- Threat model R10 holds as written for the registry. The addition is: a **package** may carry a
  `tools.starorg.` id only when it is signed by a compiled-in key and a slot with that id exists.
- A general loader (`Registry::register_loaded`, ids not known at build time) is the later step.
  It reuses the runner, the package reader and the services unchanged.

## 6. Conflicts with the older rules, and how each is settled

| Conflict | Settled as |
|---|---|
| R16 refuses loopback and private targets for sandboxed plugins; relays run at home and on this PC, and today's address rules accept them (`crates/starorg-relay/src/addr.rs`) | R16 stays for manifest-named `net` hosts. `user_origin` is another capability with another shape: the user types the address into a host field; the plugin cannot name a host, a port, a path, a method, a header or a body; the only requests are a WebSocket upgrade on `/ws`, a POST to two fixed paths and, **(12-28)**, a GET to two fixed paths (`/rooms`, `/healthz`) that the **host** sends by itself for the room check: no plugin action asks for a GET, and the plugin never sees the answer (section 9). T5's attack (reading `/api/snapshot`, posting `/api/trigger`) needs a free path or a GET whose answer reaches the plugin; neither exists. Added: loopback, private and link-local targets need one extra confirm in host UI, the app's own ports (bridge, MCP, LAN view, overlay, the game's port) are refused, and both are checked on **every** connection (section 9) |
| `net` takes exact DNS names; the relay needs the user's address | `user_origin` (above). `net-user-address` stays built-in only and loses its last user when the built-in relay is deleted |
| The reserved id | The slot (section 5) |
| `shared` hands data to code the user installed; the old answer to Start sharing was given to compiled-in code | Sharing does not carry over: consent version 3 ([relay plugin](relay-plugin.md), migration) |
| Team data: "the host keeps no copy" ([party and fleet](relay-party-fleet.md) section 8) | Cannot hold in a sandbox: the validated team must live in the host to be drawn. See section 18 |
| `signal_sources`: [the host spec](v2-plugin-host.md) gives `replay` and `mock` to any plugin; rule 1 of section 5 makes it one of the first-party keys | The stricter reading (S8): a list naming more than the game is refused for every plugin that is not a first-party built-in (loaded, or built in with `party = "third"`), `SealError::FirstPartyOnly`; in a package it is refused whatever the stub says (`CeilingError::NeverInAPackage`). `["game"]` written out still passes. The host spec carries a note at both places |

## 7. Limits

All in the host. "p" marks a proposal to be confirmed by measurement in task S2 or S9.

| What | Limit |
|---|---|
| Package | 8 MiB packed, 16 files (existing rule); `plugin.wasm` at most 4 MiB (p) |
| Memory | 64 MiB (as probed); one memory, one table of at most 20 000 elements (p), one instance |
| One function's translation | a single resume asking for more than 2 million fuel is a trap (p) |
| Fuel slice | 1 million (as probed) |
| Deadline per call | 250 ms (as probed); 2 s for instantiate and `start` (p); 1 s for an event with a body above 256 KiB (p) |
| Overruns | one trap, or three deadline overruns in 60 s (p): the plugin is `Failed`, its socket is closed, its team is emptied. It starts again only by the user |
| Work over time | 2 s of plugin run time in any 10 s (p), which is a fifth of one core. Over it the plugin is `Failed` |
| Event queue | 256 entries (p); `frame` is latest-wins; queued `ws_text` bodies above 8 MiB in total close the socket (p) |
| Answer | at most 32 actions and 256 KiB (p) |
| `ws_send` | 64 KiB a message, 60 a second (today's caps) |
| Inbound WebSocket message | 1 MiB while sending only, 4 MiB while receiving (`publisher.rs:70`, `:72`) |
| WebSocket timeouts | connect 15 s, send 10 s, ping after 45 s idle (`publisher.rs:56`, `:62`, `:65`) |
| Reconnect | the host holds a `ws_open` back: 1 s after the last connection ended, doubling to 30 s (today's `BACKOFF_MIN` and `BACKOFF_MAX`, `publisher.rs:57-58`), back to 1 s after a connection that lasted 60 s (p) or a user's own action. While the final-close lock holds (section 9): not at all. A renewal never resets the floor |
| Room check (host only) | `GET /rooms`: 8 s, 256 KiB, no redirect, `Retry-After` honoured up to 600 s; `GET /healthz`: 1 KiB read; both at most 6 a minute (p) |
| `http_post` | 20 s, 64 KiB answer, no redirect, at most 6 a minute (p); the request holds only what section 4 lists |
| Secret | the token at most 4096 bytes; 6 writes or deletes a minute (p) |
| `sign_in_open` | one per `sign_in` event |
| `status`, `team` | 4 a second each; a `team` message at most 32 KiB (`wasm::MAX_TEAM`). **Measured in S6 (12-28):** the largest team the rebuild keeps unchanged (12 members of 64, 16 squads with a parent each, every optional present, names and the class of `"` that JSON escapes to two bytes, other text of four-byte characters at its cap, every number at its longest) is 29 185 bytes of canonical JSON (`team_input_tests.rs`, `a_full_team_is_measured_and_fits`), so 32 KiB stands with about 3.5 KiB to spare |
| Timers | 8 slots, 50 ms to 15 min |

**Not measured (12-28):** a `snap` with a full squads topic (up to 1024 entries of 1 KiB,
`team.rs:30-32`) inside the 1 s deadline for large bodies and the 2 s in 10 s budget, in the
interpreter. The relay repository's mock host is native and cannot measure it. It is measured
in the app's ignored engine test through `STARORG_PLUGIN_WASM` once R3's guest exists, and again
in S13; the number is written here. If it does not fit, the deadline for bodies above 256 KiB is
raised, not the fuel slice.

Time spent in host code is not covered by fuel. That is why no action waits: every action is
queued and its result comes back as an event.

## 8. Filtered data

The plugin never sees the raw frame, a catalogue signal or `Game.log`. The host runs the filter
that the publisher runs today (`frame_data`, `signals_data`, `session_data`,
`crates/starorg-relay/src/filter.rs:198-235`) and hands over the result.

Rules (each has a test)

1. `frame` at most once a second, latest wins. `signals` and `session` on change.
2. The host writes the `shared` marker. Data of a group that is off is never in an event.
3. A group turned off takes effect in the host at once and ends the instance (section 4, "Restart
   instead of trust"), so no instance holds data of a group that is off.
4. The player's own life state is computed in the host (`crates/starorg-telemetry/src/life.rs`)
   and added before the filter, only while See my team is on and only with the pilot group.
5. Ended streams, replay and the mock never reach the plugin. The stream session check stays in
   the host.
6. In the modes `idle` and `view` no `frame`, `signals`, `session` or `help` event is delivered.
   In `idle` the plugin runs only so that sign-in and renewal work.
7. Need help stays tied to the user's press (the 0.6 s hold, one call per 10 s). The `help`
   event carries place and system whatever groups are on; this is the one deliberate exception
   and is unchanged from today. Why the key cannot call (the seven reasons on `local/2.3`) is
   worked out and worded by the host; the plugin adds only `help_ready`.
8. The preview in the window shows exactly what the host hands over.

Catalogue signals are not a substitute in 2.3: values are missing or renamed, location would need
an identity grant, and the host would stop enforcing the user's groups (research).

## 9. Network and secrets through the host

A guest has no sockets. A new crate, `starorg-plugin-net`, holds the WebSocket client, the POST
client, the two GETs of the room check, the loopback callback and the address check. Its dependencies are the ones
`starorg-relay` has today (Tokio, `tokio-tungstenite` with the OS TLS stack, `ureq`), so no new
third-party crate comes in.

- **Address**: the host's field, parsed by today's rules (`wss`/`https` to any host, `ws`/`http`
  only to loopback), plus section 6. A changed address turns sharing and See my team off and
  starts a fresh instance that gets only the new address's secrets.
- **Every connection is checked** (threat model enforcement point 4), each WebSocket connect,
  each POST and each GET, not only the save: the host resolves the name, sorts every answer into public,
  private or link-local, and loopback (an IPv4-mapped or translated IPv6 answer, `::ffff:0:0/96`
  or `64:ff9b::/96`, is sorted by the IPv4 address inside it; R16's outright refusal of those
  stays for manifest-named `net` hosts, section 6), and connects to an
  address it checked, with the typed host
  name for TLS. If any answer is in a class the user has not confirmed for this address, nothing
  is connected and the page asks. Unspecified and multicast answers are refused. The port is
  compared with the app's own ports as they are at that moment. **Verified in S7 (12-28)** by a
  build and a test (`tls_goes_to_the_checked_address_with_the_typed_name`): the WebSocket opens
  its own `tokio::net::TcpStream` to the checked addresses and hands it to
  `tokio_tungstenite::client_async_tls_with_config` with the typed `wss://<host>/ws` URL, and the
  POSTs and GETs use `ureq::Agent::with_parts` with a resolver (`ureq::unversioned::resolver`,
  not covered by ureq's semver: pinned by the lock file, re-checked on a ureq bump) that gives
  back only the checked addresses; both put the typed host name into the TLS ClientHello (SNI),
  which native-tls also checks the certificate against, and neither looks the name up again.
  ureq's proxy from the environment is switched off, since a proxy would connect to an address
  nobody checked.
- **WebSocket**: one connection per plugin. The host owns it, so a stop closes it at once and no
  hello can go out after a stop: a `ws_send` after `stop` is dropped. The two-second wait for a
  hello on its way (`HELLO_WAIT`) is not needed any more.
- **POST**: same origin, two fixed paths, no redirect.
- **Room check (12-28)**: a host service the plugin has no part in. Before the app asks
  "Reconnect to the last room?", the host sends `GET /rooms` with the
  stored token (never to an address the token was not stored under) and reads the answer with
  the rules that move to `starorg-share` (`parse_rooms`, `MyRooms`): open, another room has the
  name, not listed, sign in again, or "the relay answers" from `GET /healthz` when `/rooms` gives
  404 or there is no token. It runs with no instance connected and in every mode. With
  "Reconnect by myself" no check runs, as in 2.2 (`session.rs:269-273`): what protects that path
  is the id in the `hello`, close 4409 and the lock below. Why in the
  host: it decides a question of consent, and an answer handed to the plugin would be a GET
  whose body reaches installed code (section 6). The cost is two more relay-shaped paths and one
  parser compiled in (section 18, Open 8).
- **Final closes and their lock**: the host reads the close code itself. 1008, 4401, 4403 and
  4409 set a lock that is host state, keyed by address and room, outside any instance. While it
  holds, every `ws_open` is refused. It is lifted only by: Try again; a save that changes
  address, room, name or room password; a new browser sign-in or a pasted token; Start sharing
  or See my team switched on by a click; the answer to the reconnect question; "Join the new
  room". For 4401 alone also by an accepted `secret_set` of a newly issued token (the renewal,
  as today). Never by a mode change the host made (the stream starting or ending, the leave
  clock, the launch settle, the game coming back), a new instance, or, for 1008, 4403 and 4409,
  a `secret_set`. 4409 shows the host's fixed text (`OTHER_ROOM_REASON`), never the relay's.
  The "wrong room" answer after a reconnect is matched by the host on its own cleaned close
  reason, as today (`session.rs:665`); the plugin is not asked.
- **The room id** is read by the host, not handed over by the plugin: from the first text
  message of a connection the host takes the one field `room_id` of a `welcome` with a typed
  read (`WelcomeRoom`, `RoomId::parse`: exactly 32 lowercase hex characters; both move to
  `starorg-share`) and stores it as a setting under address and room, never as a secret. A
  welcome without one never clears a stored id. It is dropped when address or room changes, when
  the user picks "Join the new room" after 4409, when a room that is not listed is dismissed
  (`session.rs:469-472`, `:506-510`, `:684-688`) and at uninstall. So no value a plugin chose
  decides the room check, and "nothing a plugin wrote itself is kept" holds but for the token.
- **The session has a gate.** The launch settle's question, "Reconnect by myself", the leave
  clock, the room check, Try again and the rejoin when the game comes back run only while a
  package is installed, the slot is switched on, the plugin is not `Failed` and its readiness is
  ready. In every other state (none, blocked, list too old, failed, off) the session sends no
  request, reads no secret and asks nothing; the launch settle then only switches sharing and
  See my team off. Remove saved sign-in and the display of the stored sign-in are not part of
  the session and stay.
- **Sign-in**: only after the user's click. The host binds `127.0.0.1` on a random port, makes
  the state, opens the browser at the saved address, checks the state in constant time, serves
  the fixed answer pages and keeps the code. The plugin does PKCE (from host random bytes), asks
  for the exchange with its verifier and reads the answer.
- **Secrets**: stored by the host in the OS keyring under plugin id, name and current address
  (the door also under the room), with hashed entry names as the patch-repo tokens have
  (`Slot::PatchRepo`, `app/src-tauri/src/tokens.rs`) and, like them, no file fallback on Windows. Passwords and pasted tokens are typed into host fields. The
  plugin does see the token, because the relay's hello carries it; what limits that is that the
  plugin's only network target is the token's own relay. Hiding the token would need
  more relay-specific code in the host.
- **What the page shows of the sign-in** ("As `<name>`, expires ...", "Your sign-in is for
  another relay") is the host's: it reads the claims of the stored token for display only, as
  today (`ClientToken::claims`; `app/src-tauri/src/contract/relay.rs:192`), and knows the
  address the token is stored under. That parser stays in `starorg-share` with the check for a
  pasted token.
- **Remove saved sign-in** is a host action that works with the plugin missing, blocked or
  failed.

**Decided in S7 (12-28), the stricter reading where the text left room.** Code:
`crates/starorg-plugin-net/` (`target.rs` the address check, `ws.rs` the WebSocket, the floor,
the lock and the room id read, `http.rs` the two POSTs, `rooms.rs` the room check, `signin.rs`
the callback). Copied from `starorg-relay`, which stays as it is until S16. It depends on what
`starorg-relay` already has (Tokio, `tokio-tungstenite` with native-tls, `futures-util`, `ureq`
with native-tls, `url`, `sha2`, `getrandom`, `base64`, `serde_json`) and on `starorg-share`;
`starorg-plugin-api` is a dev-dependency only (drift tests of the caps, grammars and failure
codes), since only the app and the plugin host may depend on it.

- **Address classes.** Every answer is sorted, and one answer in a class not confirmed refuses
  the name. Beyond the classes named above: `0.0.0.0/8` counts as unspecified; `240.0.0.0/4`, the
  broadcast address, the deprecated IPv4-compatible `::/96` and `::ffff:0:0:0/96` are refused as
  reserved; `100.64.0.0/10`, `192.0.0.0/24`, `198.18.0.0/15`, `fec0::/10` and `64:ff9b:1::/48` are
  sorted as private. A `ws://` or `http://` address (allowed for loopback names only) is refused
  when any answer is not loopback. The app's own ports are refused whatever the class. An IP
  literal is not looked up. The lookup is given up after the request's own time limit.
- **WebSocket.** `stop` drops the socket at once, without waiting for a close frame (no send can
  hold it); `ws_close` does the same. A send before the upgrade is done is refused. Binary
  messages are dropped. The floor counts every attempt that reached the connect, a stop included;
  the first open of a slot is not held; a refusal by the lock or by mode `idle` does not count.
  `ws_open` while a connection is open or waiting for the floor is refused, never queued.
- **The room id read.** From the first text message only, the host reads `op`, `caps` and
  `room_id` and nothing else: `op` must be `welcome` and `caps` must name `room_id`, as
  `WelcomeRoom` reads it today (an id without the cap is not believed). The message itself still
  reaches the plugin unchanged, after the id.
- **POST.** Every asked-for POST counts against the 6 a minute, a refused one too. An exchange
  aimed at another relay than the sign-in's is `refused` (no request). The token is sent only
  when the origin it is stored under is this relay's and it is bound to this relay. A body that is
  not UTF-8 is read with replacement characters and checked against 64 KiB again.
- **Room check.** The 6 a minute is one budget for both GETs; over it `/rooms` answers `Busy`
  with the wait. `/healthz` keeps today's 20 s. A redirect on `/healthz` is an answer (below 500)
  and is not followed, as today.
- **Callback.** The code's grammar (1 to 512 of `A-Za-z0-9-._~`) replaces today's "1 to 256 of
  anything"; outside it the callback ends with `bad_callback`.

## 10. Typed team input

The plugin keeps the relay's room picture and hands the host a finished team (`team` action).
What a plugin sends is untrusted in the same way as what a teammate sends.

- The host does not deserialize into the type the window reads. It parses into an input type and
  **rebuilds** every value: at most 12 members out of a count of at most 64; fleet indexes unique
  and below the member count; name at most 32 bytes with hidden characters made visible; ship 48
  and place or system 64 characters; class 64 printable ASCII; target id from the allowed set;
  hull, shield, fuel, health and oxygen finite and 0 to 1 or absent; ages at most 86 400 s; help
  time left at most 300 s; an unknown enum value refuses the whole message.
- **Squads (12-28)**, rebuilt the same way ([squads](relay-squads.md), section on the model): at
  most 16 squads; a squad's id unique, 1 to 62 bytes of `A-Za-z0-9_.:-`; its name at most 40
  characters, cleaned by `squad_name` (which moves to `starorg-share`); its type one of command,
  flight, ground, support, logistics, anything else read as the fallback type as today; its
  parent absent or the id of another squad in the list, a loop cut at the squad that closes it;
  depth worked out by the host, never read. A member's `squad` is absent or an id in the list,
  otherwise cleared; `lead` is kept for the first member of a squad that claims it and cleared
  for the rest; `my_squad` is absent or an id in the list.
- Squad data (squads, `my_squad`, a member's squad and lead, a squad name in a help call) never
  reaches a stream, with or without the Teammates switch (the `stream_team` allowlist,
  [squads](relay-squads.md) section 3; `app/src-tauri/src/overlay/panels_tests.rs:361-372`).
  Otherwise it follows every rule of the team.
- The other fields a plugin supplies are rebuilt too: `me` and a target's `by` by the member-name
  rule, a target's age capped like every age, every text cleaned like the name, everything else
  a closed enum or a bool.
- The host ages the team: time since arrival is added to every age and taken from the help time.
- **How S6 reads these rules (12-28)**, the stricter reading where the text left a choice:
  a broken rule refuses the whole message (more than 12 members, a count above 64, a count
  below the members sent (the members shown are some of the room), more than
  16 squads, a name outside the label rule, a class outside 1 to 64 printable ASCII, a share
  that is not finite or outside 0 to 1, a target id outside the relay's id rule, a repeated or
  out-of-range fleet index, a squad id outside its grammar or repeated, a squad name empty once
  cleaned). Only what this section says is cleared, cut or capped is not refused: a member's
  squad and `my_squad` not listed (cleared, and a lead with them), a second lead, a parent that
  is not listed or is the squad itself (top level, as a cut loop), ages (capped at 86 400 s),
  the time a call has left (capped at 300 s) and free text (ship, place, system: control
  characters dropped, hidden characters made visible as in a name, then cut). A loop is cut by
  taking parents in list order: the squad whose parent would close a loop is top level. The
  squad order is kept as sent. A name is the relay's label as sent (1 to 32 bytes), made
  visible after the check, so the plugin sends labels, not names already shown. The help call
  of the input has no squad field, so a squad name reaches a help call only as the squad of a
  listed member. A counter that goes down raises no alert and is the new baseline (today's code
  alerts on any change). Squad data reaching a stream is the app's `stream_team` allowlist;
  `starorg-share` has no stream projection, so the stream half of `stuffed_team` is S9's.
- The host empties the team at once, tells the window, and drops the instance on: Stop sharing,
  Sign out, the plugin off, See my team off, Live telemetry off, a changed address, the stream
  ending, app exit ([party and fleet](relay-party-fleet.md) section 14, `stops_empty_the_team`),
  and also on: a changed room, name in the room or room password, any group turned off, Remove
  saved sign-in, a trap or failure, a block, removal, an approved update, and **(12-28)** the leave clock
  running out after the game closed and a final close (1008, 4401, 4403, 4409). After Stop sharing with See my team
  still on, the new `view` instance fills it again.
- A team that was not refreshed for 20 s (p) by the host's clock, from arrival, is dropped. The
  message has no say in that.
- Alerts: the message carries three rising counters (downs, deads, helps). An instance's first
  team sets the baseline and never alerts. The host maps a later rise to `team_down`, `team_dead` or `team_help` with fixed words; the existing 10 s cooldown applies.
- All rules of [party and fleet](relay-party-fleet.md) sections 8 and 14 still hold: team data is
  in memory only and never in logs, Activity, diagnostics, recordings, LAN view, the bridge or
  MCP; a stream gets it only by that source's own switch. The types keep `Debug` that prints
  counts only. Events and actions are never logged, in any build.
- Residual: validation makes the data safe to draw, not true. A hostile plugin can invent
  teammates. The panel's settings name the plugin as the source.
- With no plugin installed the five parts read "Needs the Telemetry relay plugin" instead of
  "Not in this version" (`app/src/lib/designer/team.ts:436`). The team has three readers in the
  app, all of the host's copy: the window, the display window and the game overlay
  (`relay_team` in `display-commands.json` and `game-overlay-commands.json`).

## 11. Host-rendered settings and status

No plugin draws anything. The window draws one generic plugin page from host facts.

- **Form from a schema**: address, room, name in the room; room password and pasted token (a
  write-only field with Remove); See my team; the six group switches with their field lists,
  which come from the host's filter table. The manifest schema needs additions for this (secret
  and address types, field dependencies, per-field errors, action buttons). **In 2.3 these are
  not added**: the slot's page is first-party UI over host-owned settings. The general form
  renderer waits for the second plugin.
- **First-party UI, in every version**: the Start sharing question, Stop sharing, the join-link
  dialog, the migration note of [the relay plugin](relay-plugin.md) section 6 (it replaces the
  "sharing was on before the update" question, which 2.3 does not show), Never sent, the preview, and
  **(12-28)** the session: "Reconnect to the last room?" with what the room check found, "When
  the app starts: Ask / Reconnect by myself", the leave-after minutes and the leave clock, "Join
  the new room" after 4409 (`RelayAskNotice.svelte`, `relay_answer`, `RelayStatus.ask` and
  `.leave`), and the Need help key's reason.
- **Where the page is (12-28).** Today the relay panel is mounted three times. All three stay,
  as one component over the slot's facts: Settings > Add-ons > Plugins > Telemetry relay; Live >
  Sharing > Team relay (`share-relay`); the "Relay settings" drawer on Live telemetry. With no
  package the first shows the row with **Install**, the second the same text and button in place
  of the panel, and the drawer's button is not drawn. An accepted join link opens the drawer as
  today, or the install dialog.
- **First-run setup**: the Plugins step (`app/src/components/wizard/extras.ts:16`, `:39`) lists
  the relay as "a plugin you install later under Settings > Add-ons > Plugins" with no switch and
  no address field. Setup installs nothing and asks GitHub nothing.
- **Dropped**: the five-step setup wizard. The one page opens at the first missing item.
- **Status**: a `status` action with a closed enum (off, connecting, waiting, connected,
  needs_sign_in, replaced, refused, unreachable), a closed reason code, a closed sign-in error
  code, the accepted member name and retry seconds. **No free text.** The words for every code
  are the host's; an unknown code refuses the action.

  Fields (fixed in S3, 12-28): `state`; `reason`, required with `needs_sign_in`, `refused` and
  `unreachable`, one of that state, absent otherwise; `sign_in_error`, required with the reason
  `sign_in_failed`, a plugin code of section 4, absent otherwise; `member`, only with
  `connected`, by the label rule; `retry_in_s`, 1 to 30, required with `unreachable`, absent
  otherwise. A host-only value refuses the action.

  | State | Reasons the plugin may send | Host only | Today (`publisher.rs`) |
  |---|---|---|---|
  | `off`, `connecting`, `waiting`, `connected`, `replaced` | none | - | `Status::Off` .. `Replaced` |
  | `needs_sign_in` | `token_missing`, `token_expired`, `sign_in_failed` | `token_other_relay` (from the stored token's claims) | `NeedsSignIn`: no token, close 4401, a refused renewal; a token of another relay |
  | `refused` | `relay_says` (the page shows the host's cleaned close reason), `limits_too_small` | `origin_not_allowed` (4403), `other_room` (4409) | 1008 with the relay's text; "the relay's limits are too small to publish"; "origin not allowed"; `OTHER_ROOM_REASON` |
  | `unreachable` | `connect_failed`, `no_hello_answer`, `connection_lost`, `send_timeout`, `relay_busy`, `closed`, `sign_in_ended_again` | - | `describe()` of the connect; "the relay did not answer the hello"; "connection lost"; "the relay takes no data"; 1013; another close code; "the relay ended the sign-in again" |
- **`other_room`** (4409) is a reason of the page that the host sets from the close code. It is
  no value of the `status` action: a status that carries it is refused.
- **What the host knows itself it does not ask**: whether the socket is open, the messages sent
  on it, the room name and the sign-in come from the host. `connected` with no open socket reads
  as connecting.
- **The relay's own words** are taken from the socket, not from the plugin: for `refused` the page
  shows the close reason after the host's cleaning (control and hidden format characters out, 120
  characters; `clean_reason`, `publisher.rs:757-768`, moves to `starorg-share`), as text, marked
  "The relay says:". Not for 4409, which has the host's fixed words. On the plugin's page only, never in the Plugins row, Activity or
  diagnostics.
- The member name passes the host's label rule (`display_label`,
  `crates/starorg-relay/src/lib.rs:78`) or is left out.
- **Try again** is a host button: a fresh instance.
- **Activity**: written by the host from fixed texts (socket open and close, close codes, sign-in
  results, settings changes, a leave by the clock, a rejoin at launch), coalesced over 10 minutes
  as today.
- **The Plugins row**: `PluginHead.svelte:31` always draws a switch today. It gets a branch for
  the package state (none: **Install**; blocked: the stop text), `PluginInfo` gets the package
  state, the version and the hash, and a row with no package does not count in "n of m plugins
  on" (`pluginsSummary`, `app/src/lib/plugins.ts:199`).

## 12. Package and signature

- One file, `<id>-<version>.scplugin`: a zip with `plugin.toml`, `plugin.wasm`, `LICENSE`,
  `THIRD_PARTY_NOTICES.md` (new) and an optional `assets/icon.svg`. Limits as in
  [the repo structure](v2-plugin-repo-structure.md) section 4.
- **The limits bind the archive the zip crate reads** (decided in the S4 review, the stricter
  reading): the reader takes the last end of central directory record that ends the file
  exactly and refuses it when it is multi-disk or zip64 or its central directory does not end
  right where it starts. After the zip crate opens the file, a name written twice
  (`has_duplicate_names`) and an entry count over the cap are refused on what the crate read,
  and the crate's central directory start, entry count, comment and offset (0) must equal that
  record's, so an appended or embedded fake record cannot make the two readers see different
  entries. Test `the_archive_the_zip_reader_reads_is_the_one_checked`.
- A detached minisign signature, made with the updater's own tool (`tauri signer sign
  --app-version <version>`), checked in Rust with `minisign-verify`, which becomes a direct
  dependency. Checked on 2026-12-25 with CLI 2.12.4 and a throwaway key: the `.sig` is the
  minisign text wrapped once in base64, its algorithm is the prehashed `ED`, and the trusted
  comment has a tab-separated `version:` field.
- The reader: base64-decode, `Signature::decode`, `verify(data, &sig, false)`, and only then read
  `version:`. The last argument refuses legacy signatures; the app's updater passes `true`
  (`tauri-plugin-updater` 2.14.1, `src/updater.rs:1901-1907`), so its code is not copied.
  **Round trip checked on 2026-12-28 (S4)**: a fixture package signed with a throwaway key
  pair in the tauri CLI's format verifies through `minisign-verify` 0.3.0 with
  `verify(data, &sig, false)`, its `version:` reads, and a legacy (`Ed`) signature of the same
  package by the same key is refused with `false` (and passes with `true`). The `tauri` CLI was
  not installed, so the fixture was made by a scratch program doing what the CLI's `sign_file`
  does: `minisign` crate 0.11.0 (the library the CLI signs with), the signature text wrapped
  once in base64, rustc 1.99.0; the legacy one with `ed25519-dalek` 2.2.0. Not yet re-checked
  with a `.sig` from the CLI itself: worth doing once in S15 with the real key. Fixtures and
  how they were made: `crates/starorg-plugin-host/tests/fixtures/package-v1/README.md`; test
  `tests/package_signature.rs`.
- **A new key pair.** The app updater's key never signs a plugin, and a plugin key can never sign
  an app update. Two public keys are compiled in: current and spare. The spare's private half
  stays offline. Lost key: sign with the spare, add a new spare in the next app version. Stolen
  key: block the affected versions, sign with the spare, drop the stolen key in the next version.
- **Residual: one account.** The signing key is a secret of the relay repository's release
  environment and the index is another repository of the same owner. Whoever takes over that
  account can make a signed package and its index entry, so hash and signature are then not two
  independent checks; the user's update review is what is left. Answer in 2.3: two-factor sign-in
  with a hardware key on the account (relay plugin, R5) and the offline spare. Signing on the
  owner's own PC would close it (Open 7).

## 13. Install, update review, uninstall

**The index.** One official repository, `voidput/starorg-codex-plugins`, one generated file,
`index.json`: format number, plugins, versions with `sha256`, `size`, key id, `min_app`,
`yanked`, and the `blocked` list. It is generated from the per-plugin `entry.toml` files of the
existing design, so that design stays open. The app reads it like a patch repo: pinned numeric
repository id, the newest commit, the file at that commit, size caps, no token. There is no "add
a repository" in 2.3.

**No words and no links from the index.** The index is not signed, so nothing in it is shown as
text or opened. The download address and the notes link are built in the host from the slot's
compiled-in repository and the checked version
(`https://github.com/voidput/starorg-codex-relay/releases/...`).

**The signed statement.** Beside the index lies `statement/<id>.json` with its `.sig`, signed by
a plugin key: a fixed `kind` (so a package signature can never pass for it), the id, a rising
`counter`, `min_version`, and `lifted`, the block ids that are lifted. The app keeps the highest
counter seen and refuses a lower one. It is read with the index; without a valid one nothing is
installed or updated and no block is lifted, while an installed plugin goes on. An app release
also carries a minimum version, `MIN_AT_BUILD`. The owner makes a new statement only to raise the
minimum or to lift a block.

**Download.** From the plugin's own public repository's release. GitHub answers a release asset
with a redirect to another host (research), so the rule "no redirect is followed" is replaced for
this one request: exactly one redirect, from `github.com` to
`release-assets.githubusercontent.com`, `https` only, no credentials; then size, hash, signature.

**Checks before every install or update**: size and SHA-256 equal the index; signature valid by a
compiled-in key; signed version, index version and manifest version are equal; manifest id equals
index id and the slot's id; version not below the signed minimum or `MIN_AT_BUILD`; capabilities
within the ceiling; package limits; `min_app`.

**At every load**: SHA-256 against `installed.toml`, then the stop list.

**Update review** (threat model R7, R8): no update installs by itself. The row says an update is
there; the dialog shows the version, the notes link and the capability difference. A version
lower than the installed one is refused, and the highest version seen for an id is kept after
removal (this tightens R8, which allows a lower version after a removal).

**What ends sharing (12-28).** Consent 3 is given to the code that is installed. So each of
these writes, in `[relay_plugin]`, sharing off with its consent at 0, See my team off and
`resume` empty, before new or lifted code can start: an approved update, a block, a failed hash
check at load, uninstall. The next start of sharing is the user's press on Start sharing with
its question. Test: `update_block_and_uninstall_end_sharing`. There is no rollback: a
bad release is fixed by a higher version or by a block.

**Residual.** Someone who controls the index repository but no key can hide a new version, a new
block or a new statement. A fresh PC cannot tell an old statement from the newest one; it falls
back on `MIN_AT_BUILD`. They cannot lift a block a PC has seen or offer a version below the
minimum it has seen.

**Uninstall**: stops the plugin, closes its connection, empties the team, removes the package,
the grant, the plugin's secrets and the room id, and ends sharing as above, so that nothing
starts or rejoins by itself after a later install. The host-owned settings (address, room, name,
groups, the start and leave choices) stay in `[relay_plugin]` unless the user ticks "also forget
the relay address and room", which empties them there and writes nothing to `[relay]`. The mark
that the migration question was answered (`migrated`) stays in both cases. Panels and designs that place the
five team parts stay and read "Needs the Telemetry relay plugin".

**On disk**: `<data>/plugins/installed.toml` and `<data>/plugins/packages/<id>/<version>/` as in
the repo structure, section 6. Debug builds only: a package in `<data>/plugins/dev/<id>/` loads
without index and signature and is labelled "unreviewed". A release build has no such path.

**`min_app` before the release.** The package says `min_app = "2.3.0"` and the app is 2.1.x or
2.2.x until release-please makes the 2.3 version. The hand checks of S13 and S15 run on a build
whose version is set to 2.3.0 (the release-please branch, or a local version override); the dev
path does not skip `min_app`.

## 14. Block list

`blocked` in `index.json`: a block id that is never used twice, the plugin id, a version range or
all, a reason code, a date. No text and no link. `yanked` in the same file means no new install and a warning for those who have it.

- A block needs no signature of its own: it can only stop something, never install or start it.
  That is the patch repos' trust (TLS, pinned repository id, protected branch).
- **A block is sticky.** Every entry seen is stored on the PC as it was seen. An entry that
  disappears or changes in the index lifts nothing; a changed one is added to the stored one.
- **Lifting needs a signature**: the block id in `lifted` of the signed statement (section 13), or
  an app release that lists it. Lifting never restarts sharing.
- **When it is read** (p): before the plugin starts if the last good answer is older than 1 h,
  every 6 h while it runs, 30 min after a failure.
- **Offline** (p): the last list stays in force; a block never expires. A plugin with a network
  capability stops connecting when no list could be read for 7 days, and says so.
- The check is part of having a network plugin installed. It does not depend on "Check for
  updates" or on the patch-repo switch, and the install dialog says so.
- **What the user sees**: the plugin is stopped and its connection closed; the row reads "Stopped
  by StarOrg: " and a compiled-in text for the reason code (`security`, `terms`, `broken`,
  `withdrawn`; any other code gets one general text), with one compiled-in link to a page in the
  app's own repository, opened on a click; Remove and Remove saved sign-in still work; the five
  parts go empty with the same line. A block ends sharing as section 13 says ("What ends
  sharing"): a lift never restarts it, at once or at the next launch. There is no override. A dev package with a blocked id is
  refused too.
- A block is also compiled in: `BLOCKED_AT_BUILD` in the app, empty by default, so an app release
  can carry a stop for PCs that cannot reach GitHub.

**Decided in S5 (12-28), the stricter reading where the text left room.** Code:
`crates/starorg-core/src/source/plugin_index.rs` (types, stop list, evaluation, no request),
`crates/starorg-plugin-host/src/statement.rs` (verify, then parse), `crates/starorg-net/src/plugin_index.rs`
(the fetch and the download).

- **`index.json`**: `{"format": 1, "plugins": [{"id", "versions": [{"version", "sha256",
  "size", "key_id", "min_app", "yanked"}]}], "blocked": [{"block", "plugin", "versions",
  "reason", "date"}]}`. Every key named is required and checked: ids and versions by the plugin
  API's rules, `sha256` 64 hex digits, `key_id` 16, `size` 1 byte to 8 MiB, `block` a number
  above 0, `versions` `"all"` or `{"from", "to"}` (both included, `from <= to`), `date`
  `YYYY-MM-DD`. One bad field refuses the whole index and the old state stays; the reason code is
  the one lenient field (any other code is the general text). **Any other key is skipped
  unread**, so the generator may carry the `entry.toml` URL or a name without breaking the read,
  and none of it reaches anything shown or opened. Caps: 256 KiB, 64 plugins, 256 versions each,
  1024 blocks.
- **The statement**: `{"kind": "starorg-codex-plugin-statement", "id", "counter", "min_version",
  "lifted"}`, every key required, no other key, at most 16 KiB, `.sig` at most 4 KiB, `counter`
  above 0, `lifted` unique ids above 0 (at most 1024). The signature is the package reader's
  check (prehashed, by a plugin key, never the updater's); its trusted comment is not read. A
  statement whose counter equals the stored one but whose content differs is refused like a lower
  one. A statement lifts only blocks of **its own plugin id**, and the lifted list that counts is
  the one of the newest accepted statement (a later statement that leaves an id out brings that
  block back). A statement missing from the repository is not an error of the read; without a
  valid one nothing installs (S10).
- **The stop list on disk**: `<data>/plugins/index-state.json` (every block entry as seen, sorted,
  each once; the newest statement per plugin; the last good and last failed read), strict, no
  unknown key, compact JSON, at most 4 MiB and 16384 entries. A read that would store more is
  refused whole (the old list stays, and after 7 days a network plugin stops: never fewer blocks).
  **(S5 review)** Both caps are checked when a read or a statement is taken and again when the
  file is written, not only when it is loaded: 16384 entries of the largest size are about 5 MiB,
  so the byte cap binds first, and a state that would not load again is never made or written (a
  statement that does not fit is refused, the old one stays). A damaged file is
  an error the slot treats as "every sandboxed plugin stopped" until a read stores a new state
  (S9); a missing one is a fresh PC.
- **Evaluation**: a block beats "list too old"; when several cover a version the lowest block id
  gives the reason. A last good read more than 5 minutes in the future counts as none (the clock
  was set back), so the list is too old until the next read. **(S5 review)** It counts as none for when to read too,
  so a failed read after the clock was set back still waits 30 min. `MIN_AT_BUILD` is per plugin id; the
  app release's lift list of this section is the constant `LIFTED_AT_BUILD`, empty. The install
  minimum is the highest of the signed one, `MIN_AT_BUILD` and the version floor.
- **Addresses** (relay plugin spec, section 5: tags `v*`): package
  `https://github.com/voidput/starorg-codex-relay/releases/download/v<version>/tools.starorg.relay-<version>.scplugin`,
  its `.sig` beside it, notes link `https://github.com/voidput/starorg-codex-relay/releases/tag/v<version>`.
  The one link of a blocked row is `docs/plugin-blocks.md` of the app's repository; S11 writes
  the page.
- **The one redirect**: the address must be on `github.com`; a `Location` must be absolute,
  `https`, host exactly `release-assets.githubusercontent.com`, default port, no user or
  password; a relative one is refused. A direct `200` from `github.com` is taken (no redirect is
  not more than one). Nothing that could be a credential is ever sent. The answer is read up to
  the index size.
- `starorg-plugin-host` depends on `starorg-core` for these types (the app links both already;
  the CLI and MCP trees do not change).

What a block cannot do is listed in [the relay plugin](relay-plugin.md), "Off switch".

## 15. Store build

- The engine is an interpreter, so there is no run-time machine code in the package.
- Policy 10.1.5 allows add-ons acquired with consent after the first download; 10.2.2 forbids
  dynamic code that changes the described functionality (research; text of version 7.20). The
  text supports an optional, described plugin. **Not verified**: no certification answer exists.
- Design: one constant, `SANDBOX_IN_STORE`. On: the Store flavour has the sandbox and, like every
  2.3 build, accepts only packages signed by a compiled-in key from the official index. Off: the
  slot is `Unavailable(StoreBuild)` and the page says where to get the other installer.
- Recommended: **on**, with the plugin described in the listing and in the certification notes,
  and a working relay and account for the tester. A refusal costs one rebuild with the constant
  off. This replaces "unavailable until the policy check" (threat model T15, Open 7) only if the
  owner accepts that the answer is a person's judgement (Open 2).

## 16. Tests

No test contacts a network or a real relay. Fixtures are made-up values only.

Hostile plugins (WebAssembly text in the test, built with a dev-only assembler)

| Test | Proves |
|---|---|
| `endless_loop_is_stopped` | deadline holds within a slice; the host and a second instance go on |
| `looping_start_function` | fuel before instantiation |
| `huge_memory_and_table` | declared 4 GiB and a 4-billion-entry table are refused; growth stops at the cap |
| `one_huge_function` | the fuel-per-resume cap traps |
| `endless_recursion` | trapped, host alive |
| `any_import_is_refused` | a module with one import, of any name, does not load |
| `missing_or_wrong_exports` | refused with a named error |
| `not_wasm`, `precompiled_bytes` | refused by validation |
| `answer_out_of_bounds` | a pointer and length outside memory, or overlapping the end, is a trap, not a read |
| `oversized_answer`, `33_actions`, `bad_json`, `unknown_action` | dropped whole, counted, plugin not crashed by it |
| `every_action_without_its_capability` | one case per action: dropped and audited |
| `ws_open_in_idle`, `ws_send_after_stop` | refused |
| `a_view_socket_carries_one_message` | in `view` a second `ws_send` and one above 8 KiB are refused; no `shared` event arrives in `view` or `idle` |
| `group_off_restarts_the_instance` | a guest that saved a planted location in its memory: after the group is off, after Stop sharing and after a room change the new instance has none of it and the old one sends nothing |
| `every_restart_cause` | one case per line of "Restart instead of trust", the leave clock and the launch settle among them: old socket closed, instance dropped, team empty; group on and renewal do not restart |
| `no_reopen_after_a_final_close` | after 1008, 4401, 4403 and 4409 every `ws_open` is refused, also from a new instance and after each host-made mode change; one case per way to lift the lock in section 9; a renewal lifts 4401 only and never resets the floor; 4409 shows the fixed text whatever reason the relay sent |
| `room_id_is_read_by_the_host` | a `room` action is an unknown action; a welcome with 31 or 33 characters, upper case or a line break stores nothing; a welcome without an id clears nothing; the id of one address and room is never in another's `start`; "Join the new room" and a dismissed room drop it |
| `update_block_and_uninstall_end_sharing` | after an approved update, a block and its lift, a changed file at load, and uninstall then install, each while sharing with See my team on and `on_start = "reconnect"`: sharing off, consent 0, team off, `resume` empty; the next launch starts nothing and asks nothing |
| `session_is_gated` | with the plugin blocked, past the 7 days, failed and switched off: no question, no GET, no keyring read at launch, at game start and on Try again |
| `setup_step_asks_nothing` | the first-run Plugins step: no request, no switch and no address field for the relay |
| `room_check_is_the_hosts` | no action starts a GET; the answer of `/rooms` is in no event; the token goes to no other address; a redirect is refused; `/healthz` carries nothing of the player |
| `http_route_is_closed`, `http_post_is_typed` | a route outside the enum, an extra field, a wrong verifier, an exchange with no sign-in or a second one, a refresh with no token: no request |
| `secret_names_are_closed`, `only_an_issued_token_is_kept` | a name other than `token` is refused, as is a value that was not in the last auth answer; another address's secret is never delivered |
| `challenge_and_code_grammar` | 42 or 44 characters, `&`, `%` or a line break: no browser opens; a bad callback code is refused |
| `no_plugin_no_relay` | with no package installed and a full 2.2 `[relay]` saved, `on_start = "reconnect"` and `resume` set among it: no socket, no listener, no request (the two GETs included), no keyring read, no question |
| `flooding` | 10 000 `ws_send`, `status`, `team` and `timer_set` in one answer and across answers: caps hold, memory flat |
| `slow_flooding` | eight 50 ms timers that each work 200 ms fail the plugin by the 10 s budget; `ws_open` in a loop keeps the reconnect floor; `secret_set` in a loop stays at 6 a minute; a second `sign_in_open` for one click is refused |
| `address_checked_on_every_connection` | a resolver stub: public at the save, loopback later; one public and one private record; an app port changed after the save: nothing connects until confirmed, or it is refused |
| `three_overruns_fail_the_plugin` | `Failed`, socket closed, team empty |
| `stuffed_team` | 100 000 members, 1 MB names, NaN, control and bidi characters, unknown enum; 17 and 10 000 squads, a parent loop, two leads in one squad, a member in a squad that is not listed, a sent depth; planted text in `me`, a target's `by` and a help call's squad name: caps hold or the message is refused; the serialised team contains none of the planted strings, and what a stream gets holds no squad field |
| `stuffed_status` | bidi, zero-width and control characters in the member name, free text, an unknown code, `connected` with no socket: none reaches the page; the close reason is cleaned and marked |
| `canary` | a synthetic handle and ship name placed in every raw-frame field never reach an event (the filter's `FORBIDDEN` pattern) |
| `nothing_is_logged` | with planted names in events, actions and the team: Activity, the log, the audit list and the diagnostics text contain none |
| `stops_empty_the_team` | the list of section 10, one case for every entry (the leave clock and a final close too); the team event fired; a team not refreshed for 20 s is gone whatever the message says |

Hostile packages

| Test | Proves |
|---|---|
| `zip_slip`, `absolute_path`, `symlink`, `nested_archive` | refused |
| `too_many_files`, `too_big_packed`, `zip_bomb` | refused by count, packed size and unpacked size |
| `wrong_hash`, `wrong_size` | deleted and reported |
| `unsigned`, `bad_signature`, `signed_by_the_updater_key` | refused |
| `signed_version_differs_from_manifest_or_index` | refused |
| `wrong_id`, `capability_above_the_ceiling`, `trusted_or_frames_key` | refused |
| `legacy_signature` | a signature that is not prehashed is refused |
| `lower_version`, `lower_after_removal` | refused |
| `old_signed_version_below_signed_minimum` | refused on a fresh install, by the statement and by `MIN_AT_BUILD` |
| `statement_counter_never_goes_back`, `statement_with_a_package_signature` | refused, old state kept |
| `block_text_is_fixed`, `index_text_and_links_are_ignored`, `notes_link_is_built_by_the_host` | planted text and links in the index appear nowhere |
| `changed_file_after_install` | hash check at load refuses |
| `redirect_to_another_host`, `two_redirects`, `redirect_to_http` | refused |
| `index_too_big`, `index_bad_json`, `index_from_another_repo_id` | old state kept |
| `blocked_stops_a_running_plugin`, `blocked_survives_offline`, `seven_days_without_a_list` | section 14 |
| `removed_block_stays_without_a_signed_lift`, `changed_block_is_added` | a block goes only by a signed lift or an app release |
| `install_and_block_without_a_restart` | not installed, installed, running, blocked, lifted, removed in one process, through the reconciler |
| `every_written_path_is_under_data` | install writes nowhere else |

Gates: the AGENTS.md list for each step, `cargo deny` and `scripts/gen-notices.sh` when the
engine arrives, the Store clippy and test line, and the `cli-deps` rule with each new crate
name. `starorg-cli` and `starorg-mcp` link none of the new crates (`starorg-share`,
`starorg-plugin-wasm`, `starorg-plugin-net`); the index and stop-list types in `starorg-core` are
data and evaluation only, with no request, as `patch_repo.rs` is.

## 17. Phases and tasks

Three phases. **A** adds crates the running app does not call, with one exception: the pure rules
that move to `starorg-share` (S1, S6) are re-exported by `starorg-relay`, unchanged. Socket and
listener code is **copied** in phase A, not moved. **B** builds the slot behind a cargo feature that
is off, so the built-in relay is untouched and shipped builds do not change. **C** switches over
and deletes. After every task the workspace builds, the gates pass, and the built-in relay works
as it does today until S16.

Size: S up to a day, M two to three days, L a week. Sizes were set again on 2026-12-28; S19 and
the split of S18 are new.

**Which release.** Phase A changes no shipped build (new crates nothing calls, re-exports).
Phase B may merge while 2.2 is being finished only because each of its tasks is **additive**,
and that is part of the task:

- S9, S19, S14: code under `cfg(feature = "relay-plugin")`, off by default.
- S10: new slot commands and contract types under the same feature, **beside** the 14 relay
  commands, which stay registered and unchanged (`app/src-tauri/src/contract/mod.rs:868-881`)
  until S16. The fields added to `PluginInfo` are the one change a shipped build sees; they are
  empty there.
- S11: new components beside the old ones, chosen by a build fact from the backend (as
  `RELAY_AVAILABLE`, `app/src-tauri/src/relay.rs:73`, is today). The old window files and their
  tests go in S16, not before.
- S12: the settle and the import are functions in `starorg-core` (which has no such feature and
  needs none) that only slot code calls. `[relay_plugin]` in the `Config::save` keep-list does
  nothing in a build without the slot.

Phase C is 2.3.

| Id | Size | Phase | Depends on | What | Files | How it is checked |
|---|---|---|---|---|---|---|
| S1 | M | A | - | Split the pure rules out of `starorg-relay` into a new crate `starorg-share`: groups, filter, link, address, label rules, the invite half of `secret.rs`, the client-token shape and claims, `clean_reason`, the link scheme constant, and the pure half of `rooms.rs` (`RoomId`, `MyRoom`, `MyRooms`, `parse_rooms`, the 4409 code and its text, the limits, and `WelcomeRoom` for the host's read of the room id). `starorg-relay` re-exports them. Its tests move with it (filter 11, secret 4, addr 3, groups 3, link 3, lib 2, the pure ones of rooms 2: 28 in all; the other 4 room tests need `protocol::Welcome` or a socket and stay until S7 and R2) | `crates/starorg-share/` (with `src/rooms.rs`), `crates/starorg-relay/src/lib.rs`, the six per-crate edits | Every existing relay and app test passes unchanged; `cli-deps` |
| S2 | L | A | - | `starorg-plugin-wasm`: wasmi behind a trait, the rules of section 3, the four exports, limits of section 7. Raise nothing else | `crates/starorg-plugin-wasm/`, `Cargo.toml`, `deny.toml` if needed, `THIRD_PARTY_NOTICES.md` | The engine rows of the hostile-plugin table; `cargo deny`; installer size before and after written into this file |
| S3 | M | A | - | Event and action types with caps, strict parsing, the grammars of section 4 (`room_id` in `start` and the squad fields of `team` among them); **the closed value lists** (status reason, sign-in error, `http_failed` class, `stop` reason, the field names of `team`) are fixed here and written back into sections 4 and 11 as tables; golden fixtures and a `SHA256SUMS` file over them | `crates/starorg-plugin-api/src/wasm.rs`, `fixtures/wasm-v1/` | Fixture round-trip test; one bad fixture per rule, with challenge, verifier, code and token among them; the sums match |
| S4 | M | A | - | Package reader, minisign check, `installed.toml`, version floor. First step: a fixture signed with the updater's tool passes the reader of section 12 | `crates/starorg-plugin-host/src/package.rs`, `installed.rs` | The package rows of the hostile-package table |
| S5 | M | A | S4 | Index and statement types, the sticky stop list and its evaluation in the core; the fetch and the one-redirect download in the net crate | `crates/starorg-core/src/source/plugin_index.rs`, `crates/starorg-net/src/plugin_index.rs` | The index, statement, redirect and block rows, against an in-test server |
| S6 | L | A | S1 | Validated team input: output types and text rules (`squad_name` too) move from `team.rs` to `starorg-share`; the rebuilding parser with the squad rules of section 10; aging; the measured size of a full team written into section 7 | `crates/starorg-share/src/team.rs` (output types, text rules, aging and the 20 s drop, alert counters); `crates/starorg-plugin-host/src/team_input.rs` (the rebuild: `starorg-share` may not depend on `starorg-plugin-api`, whose input type it reads, so the host, which may depend on both, holds it) | `stuffed_team`; today's 21 team tests still pass |
| S7 | L | A | S1 | `starorg-plugin-net`: WebSocket, POST, the two GETs of the room check (`rooms.rs:146-180`, `signin.rs:382`, `:506-518`), loopback callback, address class and own-port check on every connection, reconnect floor, the final-close lock, the host's read of `room_id` from a welcome. Copied code; the original in `starorg-relay` stays as it is and goes in S16 | `crates/starorg-plugin-net/` | Address table test for both families; `address_checked_on_every_connection`; redirect refused on POST and GET; the token goes to no other relay; callback state check; stop closes at once; `no_reopen_after_a_final_close`; `room_id_is_read_by_the_host`; mapped and translated IPv6 rows in the address table; the crate's tests of the callback, the two POSTs, `my_rooms` and `answers()` ported |
| S8 | S | A | S3 | Manifest keys of section 5, first-party-only rule, after the pattern of the `screen` refusal; `party` in a package is ignored; the ceiling check (section 5, "As built") | `manifest.rs`, `ceiling.rs`, `registry.rs`, `registry_tests.rs`, `package.rs` (`read_package_within`), `grants.rs`, `status.rs` | Refusal table: one case per key and origin; `Rule::ALL` 29 (was 26) and `Trusted::ALL` 13 (unchanged); `capability_above_the_ceiling`, `trusted_or_frames_key` at the manifest level (`starorg-plugin-api/tests/sandbox_keys.rs`) |
| S9 | L | B | S2 to S8 | The slot runner in the app behind cargo feature `relay-plugin` (off; it and `relay` exclude each other): feed gate to events, actions to services, modes and restarts, readiness from the package state, team slot, status, host Activity lines, secret store, the room id store, the Need help reasons, what ends sharing (section 13). Without the session (S19) | `app/src-tauri/src/plugins/relay_slot/`, `app/src-tauri/Cargo.toml`, `telemetry.rs` (filtered feed) | Remaining hostile-plugin rows with a scripted guest, except the session cases (leave clock, launch settle, `session_is_gated`, `no_plugin_no_relay`), which S19 adds; CI builds and tests both features |
| S19 | M | B | S9, S7 | The session in the slot, from `relay/session.rs` (957 lines): launch settle and "Reconnect to the last room?", "Reconnect by myself", the leave clock, the mask when the config could not be switched off, the room check, "Join the new room", the gate of section 9. A rejoin writes consent only into `[relay_plugin]` | `app/src-tauri/src/plugins/relay_slot/session.rs` | `room_check_is_the_hosts`; `session_is_gated`; `no_plugin_no_relay`; the session cases of `every_restart_cause` and `stops_empty_the_team`. The port of the old tests is S18b |
| S10 | M | B | S9 | Install, update review, uninstall, block state: commands, contract types, mock; the package state, version and hash on `PluginInfo`. The 14 relay commands become slot commands (`relay_answer`, the ask event, `RelayAsk`, `RelayLeave`, `on_start`, `leave_after_min` among them, and `why_off` once the Need help reasons of `local/2.3` are merged); `relay_team` keeps its name in the two window command lists. A join link with no plugin says which one it needs | `app/src-tauri/src/contract/plugins*.rs`, `app/src-tauri/src/contract/relay.rs`, `app/src-tauri/src/deeplink.rs`, `app/src/lib/contract/`, `display-commands.json`, `game-overlay-commands.json` | `samples_match_the_committed_file`; update-flow tests with `update_block_and_uninstall_end_sharing`; `install_and_block_without_a_restart`; the link test |
| S11 | L | B | S10 | Window: the slot's page at its three places (section 11), install and update dialogs, blocked and not-installed texts, the Install branch of the Plugins row, "Installed plugin (sandboxed)" with version and hash, the sharing indicator from host facts, the setup step, the reconnect notice over slot facts. The files and tests are listed in [the relay plugin](relay-plugin.md), "Window" | `app/src/components/settings/`, `components/screens/SharePage.svelte`, `components/telemetry/`, `components/wizard/extras.ts`, `app/src/lib/plugins.ts`, `app/src/lib/designer/team.ts`, `app/tests/` | Node tests for state-to-text; `setup_step_asks_nothing`; `npm run check`; a pass on the mock backend; every `app/tests/relay*.test.ts` case ported or listed as gone |
| S12 | L | B | S9, S10, S19 | Migration of [the relay plugin](relay-plugin.md): the settle at every start (which also clears `resume`), the note and the import, each asked once (`migrated`); the import copies room id, `on_start` and `leave_after_min`, **never `resume`**, and stores the token under the relay its own record names; Remove saved sign-in, which keeps the marks | `crates/starorg-core/src/config.rs`, `app/src-tauri/src/tokens.rs`, slot | Tests: a 2.0 and a 2.2 config and keyring fixture; marks honoured; nothing started; a config written by 2.3 while sharing gives `sharing() == false` when read as 2.1 reads it, **and the 2.1 launch settle run on it starts nothing and asks nothing** (`downgrade_never_rejoins`, on a frozen test-only copy of the 2.1 decision: the `[relay]` reader, `sharing()`, `switched()`, `askable`, `restored` and both branches of `settle_launch` as of v2.1.0, kept in the core crate's tests and exempt from S16's "no `relay/` left"; fixture with `plugin = true`, a valid address and room, token and door; once with `resume` holding sharing, once See my team, once in Ask mode; a control run on the unsettled file must switch on); `settle_runs_at_every_start`; `import_never_copies_resume`; `import_token_of_another_relay`; `import_delete_fails_marks_old`; a reinstall asks nothing and keeps `[relay_plugin]`; a stale `Config::save` cannot switch sharing back on |
| S13 | M | B | S9, relay R3 | The real plugin package runs in a `relay-plugin` build against the in-process test relay (how it gets there: below the table) | an `#[ignore]` test that reads `STARORG_RELAY_PLUGIN` | The guarantees of party and fleet 4.3 and 14, re-run through the slot, by hand on Linux and Windows; a full-squads snap of 4 MiB stays inside the large-body deadline and the 2 s in 10 s budget, the number written into section 7; the package's SHA-256 and the result written into this file |
| S14 | S | B | S9 | Store constant and state | `app/src-tauri/src/plugins/relay_slot/` | Store clippy and test line; state test |
| S18a | L | B | S9, S10, S12 | Port the app's relay tests to the slot, case by case: `relay/tests.rs` (66 tests), `relay/tests_off.rs` (6), `plugins/relay/tests.rs` (19), `relay/tests/team.rs` (11; 12 with `local/2.3`) | `app/src-tauri/src/plugins/relay_slot/tests/`, with a table old name to new name in its header | Every old name is in the table with its new test, or with the reason why its subject no longer exists |
| S18b | L | B | S19, S10 | The same for the session and the contract: `relay/tests_session.rs` (16), `relay/tests_rooms.rs` (12), the 2 clock tests in `session.rs`, `contract/tests_relay.rs` (13) | the same folder and table | The same. 145 tests in all, against 91 counted on 12-25 |
| S15 | S | C | S10, S11, relay R6; owner: repos, keys, index, a published plugin release | Compile in the public keys and the index repository id | `crates/starorg-core/src/source/plugin_index.rs` | An install from the real index on Linux and Windows, by hand |
| S16 | L | C | S11 to S15, S18a, S18b, S19 | Switch over: `relay-plugin` into `default`, delete the built-in relay, `starorg-relay`, its window files and the `relay` feature; regenerate notices | see relay plugin, "What moves" | All gates; count test still 10 and `every_built_in_states_its_party` passes; `cli-deps`; no `relay.rs` and no `relay/` left; no old guarantee without a slot test (the S18 table is complete, and so is the crate table: each of the 54 tests of `crates/starorg-relay` outside `publisher.rs`, `publisher_ws.rs` and `team/tests.rs`, signin 15, protocol 7, rooms 6, filter 11, secret 4, addr 3, groups 3, link 3, lib 2, has its new home in S1, S7 or relay R2); `downgrade_never_rejoins` still runs on its frozen copy; S13 passed on the package that is published |
| S17 | M | C | S16 | Docs: the list of section 20, with a what-to-test note for 2.3 and its release notes | `docs/` | Links resolve; frontmatter check |

**How the two repositories meet.** No file of one repository is needed to build or test the other.

- The app's tests use guests written in the test itself. The real plugin enters only through the
  ignored tests, by an environment variable with a path: `STARORG_PLUGIN_WASM` (the engine test,
  relay R1) and `STARORG_RELAY_PLUGIN` (a package: the reader for R4, the slot for S13). They are
  run by hand and stand in the release checklist.
- Once the public repository has a release (S15), the app's CI may fetch that one asset in a step
  **before** the tests, check a SHA-256 written in the workflow, and set the variable. The tests
  themselves still contact nothing.
- The relay repository **copies** the few text rules it needs from `starorg-share` (same licence
  and author) and has its own serde types. It does not depend on a crate of the app.
- Its copy of `fixtures/wasm-v1/` comes with `SHA256SUMS` and a note of the app commit it was
  taken from. Its own test compares types, fixtures and sums. Drift **between** the repositories
  shows only when the script that refreshes the copy is run; that is a line in the relay's
  release checklist.

## 18. Requirements a sandbox cannot meet, and the alternative

| Requirement | Why not | Smallest alternative |
|---|---|---|
| "All relay networking, sign-in and sharing code leaves the app" (owner's decision 4) | A guest has no socket, listener, browser or keyring, and the filter and the consent must not be in code the user installs | What leaves: the protocol, PKCE, exchange and renewal logic, the room picture. What stays: a WebSocket and POST client, the loopback callback, the group filter, Start and Stop sharing, the join link, the secret store, the session (the question before rejoining, the leave clock), the room check with its parser, and the paths `/ws`, `/auth/login`, `/auth/exchange`, `/auth/refresh`, `/rooms`, `/healthz` (the full list is in the relay plugin, section 1). Paths in the plugin's manifest would not remove them: the compiled-in ceiling would have to name them. With no plugin installed none of it runs. Open 1 |
| "The host keeps no copy of the team" | The window draws from the host; the plugin cannot draw | One validated copy in host memory, emptied on every stop (section 10). The plugin's own copy is inside the instance and is dropped with it |
| The plugin never holds the token | The relay's hello carries the token and the exchange answer contains it | Secrets and network bound to one address; the token is delivered only to the instance started for that address |
| The host proves what leaves | The plugin builds the outgoing text | The host controls the input: the plugin has only filtered data, the settings, its own secrets and what the relay sent, and only since its instance started; every reduction starts a new instance, and nothing a plugin wrote itself is kept (section 4). Inside one instance it can send again what it was given while that was allowed |
| A clock in the plugin | No clock on the target | Time in every event |
| Sockets, TLS, a browser, the keyring in the plugin | No ambient access, by design | Host services (section 9) |
| A stop that reaches every copy | Offline PCs, changed builds, 2.0.x | Section 14 and the relay plugin's "Off switch" |

## 19. Which older tasks wait

Of PR8 to PR13 in [the repo structure](v2-plugin-repo-structure.md):

| Task | 2.3 | Waits |
|---|---|---|
| PR8 interface export | Hand-written types and golden fixtures (S3) | The generated file and its copy job to an SDK repository |
| PR9 package format | The reader with all limits (S4); the packer is a small tool in the relay repository | The packer as a published CLI |
| PR10 SDK crates, mock host, CLI, template | Nothing in this repository. The relay repository's guest glue and mock host are their seed | All of it |
| PR11 `plugin-repo.toml`, `entry.toml`, `check-repo` | The `index.json` reader (S5); the generator lives in the index repository | The parsers in the app and `check-repo` |
| PR12 app side | Fetch, install, update review, remove for the one official index (S5, S10) | Added repositories and the `[plugin_repos] download` switch |
| PR13 official repository | Created by the owner with one entry (S15) | Third-party entries and their review checklist |

Also waiting: grant prompts per capability class, grants for catalogue signals, R16 for named
hosts, author keys pinned at first install, the settings form renderer, PR14.

## 20. Docs to update when built

- [Privacy](../../privacy.md): the plugin section, the new requests to GitHub, the sentence "each
  other item below is off until you turn it on", the relay rows, See my team.
- [User guide](../../user-guide.md) (the relay chapter and "Set up the relay", which describes
  the wizard that goes), [Windows](../../windows.md) and [Linux](../../linux.md) (the join link
  with no plugin), [the Store listing](../../store-listing.md).
- The telemetry notes that speak of the relay or the team parts:
  [designer](../../telemetry-designer.md), [overlay](../../telemetry-overlay.md),
  [alerts](../../telemetry-alerts.md), [bridge](../../telemetry-bridge.md),
  [missions](../../telemetry-missions.md): "needs the Telemetry relay plugin".
- [The overlay test checklist](../../windows-overlay-test-checklist.md) ("Set up step by step").
- New: `docs/what-to-test-2.3.md` (update from 2.2 with the relay set up; install; import; a
  block; going back to 2.2) and `docs/release-notes-2.3.0.md`. `CHANGELOG.md` is release-please's.
- The older specs: [threat model](v2-threat-model.md) Open 7 (the Store answer of Open 2 here),
  [framework](v2-plugin-framework.md) (its phase table still has P5 in 2.2).
- [Updates](../../updates.md): the second key pair and what it may sign.
- [CI](../../ci.md), [release](../../release.md), `AGENTS.md`: the new crates and the gate rows;
  in the release checklist the two ignored tests and the migration lines beside the relay block.
- A truth note `docs/plugin-sandbox.md` from this spec and the actual diff; this file then gets
  `status: done`.
- `docs/Home.md`, `docs/README.md`.

## 21. Open (recommended answer first)

**Owner's answers (2026-12-25):** 1, the split is accepted as described here. 2, yes: the sandbox
is on in the Store build, with the constant to turn it off. 7, in the public repository's release
environment, with the owner's approval. The rest stands as recommended until the owner says
otherwise.

1. **What "leaves the app" means.** Decision 4 is met for the relay protocol, the token logic and
   the room picture. The generic network client, the filter, the consent, the join link, the
   session and six relay-shaped paths (Open 8) stay compiled in, because a sandboxed plugin has no I/O of its own (section
   18). Recommended: accept this as the reading of the decision; it follows from decision 2.
   Otherwise the only way to get the sockets out as well is code outside the sandbox, which was
   offered as a companion program and not chosen.
2. **Store build.** Sandbox on, with the listing text and a constant to turn it off. Otherwise:
   off until a certification answer.
3. **The reserved id.** Keep `tools.starorg.relay` through the slot. Otherwise a new id, with
   every stored reference migrated.
4. **Install from a file.** Not in 2.3. A signed package verifies offline, so "Install from
   file" for signed packages is cheap to add when someone needs it.
5. **Seven days offline.** Keep. Otherwise a block on one GitHub address is defeated by a
   firewall rule; the cost is a relay on a network without internet (relay plugin, "What is
   lost").
6. **Private addresses.** One extra confirm, as in section 6. Otherwise R16 as written, which
   ends home-hosted relays.
8. **The room check in the host (12-28).** `GET /rooms` and `GET /healthz` are sent and read by
   the host, so six relay-shaped paths and the room-list parser stay compiled in, not four.
   Recommended, because the answer decides whether the app asks before it rejoins, and a GET
   whose body reaches installed code is what R16 exists to prevent. Otherwise: two more
   `http` routes and the parsing in the plugin, answered through a closed code; less in the app,
   and the plugin then has a say in a question of consent.
9. **Ask before rejoin in 2.3 (12-28).** Keep "Ask / Reconnect by myself" and the leave clock as
   host features of the slot, with the same defaults as 2.2. "Reconnect by myself" then starts
   installed code sharing at launch without a press; the consent it rests on is the consent 3
   given to the installed code, and it ends with that code: an update, a block, a failed hash
   check and uninstall switch sharing off with its consent (section 13, "What ends sharing"), so
   the first start of new code is always the user's press. The rejoin when the game comes back
   is the same question as the one at launch.
10. **The room-id protocol is not released on the relay side** (`rooms.rs:2`). Its shapes may
    still change; the host's read of `room_id` and the 4409 rule follow the app's code of
    2026-12-28.
7. **Where packages are signed.** In the release environment of the public repository, with the
   residual of section 12. Otherwise on the owner's own PC, where CI only checks the signature:
   an account takeover alone then ships nothing, at the cost of a manual step for each release.
