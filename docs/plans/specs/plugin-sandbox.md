---
title: "Plugin sandbox (2.3): WebAssembly plugins, first for the relay"
tags: [docs, plans, specs]
status: active
updated: 2026-12-31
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
phases. Research items were not repeated. **Amended on 2026-12-29** (section 22): several
plugins, grants for the log stream, named hosts, storage and signals, and install from a file;
the older rules it replaces are listed in 22.1. **Amended on 2026-12-30** (22.15): private
plugins, signed with a key the user added, and two additions to api `"1"`; 22.15.12: overlay
templates, and content, live values and options for private plugins; **amended on 2026-12-31**
(22.15): anybody installs a plugin from a file, without Developer tools, in every build but the Store's; and 22.16: links into a plugin
and buttons on its page. 22.17 says how the relay's slot was built (2026-12-31). Not yet on `main`:
the Need help key's reasons (`local/2.3`: `8a4652ab`, `fb990152`, `dce96ed4`), which add a closed
list of seven host-worded reasons and are host code in the slot.

## 1. Objective and scope

**(12-29)** "One plugin" and three lines of "Not in 2.3" below are replaced by section 22: the
sandbox carries several plugins of the owner's, each with its own compiled-in ceiling; `storage`,
named-host `net` and a `Game.log` stream become grants (catalogue signals later, S9d); a signed package can
be installed from a file. Still not in 2.3: plugins by third parties, "add a repository", author
keys, `hid`, an unsigned package in a release build, plugin-drawn UI.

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
- **(12-28)** a final close (1008, 4401, 4402, 4403, 4409, 4410): the fresh instance may sign in and renew,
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
| **(12-30)** `link` | `links` | the user said yes to a link of the plugin: its name and checked values (22.16.3) |

**Actions (plugin to host).** An action without its capability is dropped and counted in the
audit list as a denial.

| Action | Capability | Host checks |
|---|---|---|
| `ws_open` | `user_origin` with `ws` | no argument: the host uses the saved address and the path `/ws`; refused in mode `idle`; held back until the reconnect floor (section 7); **(12-28)** refused while the final-close lock holds (section 9) |
| `ws_send {text}` | same | text only, size and rate caps; in mode `view` one a connection |
| `ws_close` | same | - |
| `http_post {id, route: "exchange", verifier}` | `user_origin` with `auth`; **(12-30)** or `sign_in` with a named host (22.15.8) | only while a sign-in waits for its exchange, once; `verifier` is 43 to 128 characters of `A-Za-z0-9-._~` and its S256 equals the challenge of this sign-in. The host adds the code and posts to `/auth/exchange` |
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
| `start` | `mode` (`publish`, `publish_receive`, `view`, `idle`), `settings {room, name?, room_id?}`, `secrets {token?, pass?, invite?}` (not both `pass` and `invite`), `random` (64 lowercase hex), `app_version`, `api` (`"1"`). **(12-30)** `game_running?` and `options`: 22.15.6 |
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
| `final_close` | the relay closed with 1008, 4401, 4402, 4403, 4409 or 4410 |
| `settings_change` | a changed address, room, name in the room or room password. **(12-30)** One of the plugin's own switches (22.15.6) |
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
| squad | `id`, `name`, `type`, `parent?`, `members?` (in the whole room, also those with no row), `lead?` (a name); no `depth` (the host works it out; one sent is an unknown field) |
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

**(12-29)** The one slot below becomes a table of slots, one row per plugin id, each with its
own stub as its ceiling; the relay-only host code becomes one adapter (22.2). Rule 3's grant
list gains lines of its own, a louder line, switches and more stored fields (22.5).

**The slot.** 2.3 carries one plugin, so the app compiles in a **slot** for it instead of a
general loader: a manifest stub with the id `tools.starorg.relay`, registered like every
built-in, whose code is the sandbox runner. This is the stand-in pattern of
[the host spec](v2-plugin-host.md) section 12.

- "Not installed" and "blocked" change while the app runs, and availability is fixed for the
  process. So the slot is `Available` wherever it is compiled in, and `readiness()` answers
  `Blocked(Reason)` with the code `not_installed`, `blocked_by_starorg` or `list_too_old`
  (**12-29:** and those of 22.5 and 22.6; `stop_list_unreadable` when `index-state.json` does
  not read).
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

**(12-29)** Rows 1 and 2 say what R16 means for manifest-named `net` hosts; that check is now
built, as strict as written, with no confirm that opens private or loopback targets (22.4.2).
The conflicts the amendment itself settles are in 22.1.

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
| Package | 8 MiB packed, 16 files (existing rule); `plugin.wasm` at most 4 MiB (p). **(12-29, second)** 32 files and 8 MiB unpacked with `content/` (22.10); a row may set a smaller module cap, 1 MiB when it does not say (22.12) |
| Memory | 64 MiB (as probed); one memory, one table of at most 20 000 elements (p), one instance. **(12-29, second)** 64 MiB is the top; a plugin gets 16 MiB unless its row allows and its manifest asks more, and what a plugin really holds is counted with the host's buffer and the translated code (22.12) |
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
| `status`, `team` | 4 a second each; a `team` message at most 32 KiB (`wasm::MAX_TEAM`). **Measured in S6 (12-28):** the largest team the rebuild keeps unchanged (12 members of 64, 16 squads with a parent, a number and a lead each, every optional present, names and the class of `"` that JSON escapes to two bytes, other text of four-byte characters at its cap, every number at its longest) is 30 577 bytes of canonical JSON (`team_input_tests.rs`, `a_full_team_is_measured_and_fits`), so 32 KiB stands with about 2 KiB to spare |
| Timers | 8 slots, 50 ms to 15 min |

**Measured in S13 (12-30)**, the relay plugin 2.0.0 (`plugin.wasm` 367 525 bytes) in a release
build of the engine at idle priority on a PC in use
(`crates/starorg-plugin-wasm/tests/measure.rs`, `a_full_room_is_measured`): one `snap` of
3.97 MB with 64 members and a full squads topic (1024 entries of about 1 KiB).

| What fills the message | Run time of one, each sent twice | Least memory it goes through with |
|---|---|---|
| long texts | 59 to 75 ms | 5 MiB |
| many small values, the slowest to parse | 628 to 649 ms | 5 MiB |

Both stay inside the 1 s deadline, and the usual one far inside 2 s in 10 s. The slowest one
passes the deadline on a PC about 1.6 times slower, and four of them in 10 s are over the work
budget here too: only a relay that means harm sends that, and the "Overruns" row below says what
follows. **The deadline is time on the clock, not processor time**, so a PC with far more to do
than it can counts against the plugin: at idle priority with a load of about 36, the message of
long texts passed 1 s in 2 of 8 runs. The host then started a fresh instance, which connected
again. No limit was raised for it. The 16 MiB a plugin gets when it asks for nothing are enough:
13.4 MiB was the most any made-up 4 MiB message needed (one of brackets only).

Time spent in host code is not covered by fuel. That is why no action waits: every action is
queued and its result comes back as an event.

## 8. Filtered data

**(12-29)** The next sentence holds for a plugin without the `log` and `signals` grants, so for
the relay as specified. A plugin whose ceiling and grant have them gets the host's read of
`Game.log` at one of three levels, or catalogue signals, as 22.4 says. No grant reaches the raw
frame.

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
- **Final closes and their lock**: the host reads the close code itself. 1008, 4401, 4402, 4403,
  4409 and 4410 set a lock that is host state, keyed by address and room, outside any instance. While it
  holds, every `ws_open` is refused. It is lifted only by: Try again; a save that changes
  address, room, name or room password; a new browser sign-in or a pasted token; Start sharing
  or See my team switched on by a click; the answer to the reconnect question; "Join the new
  room". For 4401 alone also by an accepted `secret_set` of a newly issued token (the renewal,
  as today). Never by a mode change the host made (the stream starting or ending, the leave
  clock, the launch settle, the game coming back), a new instance, or, for every other one,
  a `secret_set`. 4402, 4409 and 4410 show the host's fixed text (`NEW_GRANT_REASON`,
  `OTHER_ROOM_REASON`, `ROOM_ENDED_REASON`), never the relay's.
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
  See my team off and forgets what it would have reconnected to, so a gate that opens later in the
  run asks nothing and starts nothing. Remove saved sign-in and the display of the stored sign-in are not part of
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
codes), since only the app, the plugin host and `starorg-plugin-wasm` may depend on it
(**12-29, second:** corrected; the sentence named only the first two).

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
  depth worked out by the host, never read. Its `members` is kept from the rows shown of it up to
  the room's count, otherwise cleared; its `lead` follows the rule for names. A member's `squad` is absent or an id in the list,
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
  below the members sent (the members shown are some of the room; **(12-30)** a row with `left`
  does not count, as the relay's count leaves it out at once and its row stays for 60 s), more than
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
  running out after the game closed and a final close (1008, 4401, 4402, 4403, 4409, 4410). After Stop sharing with See my team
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
  "The relay says:". Not for 4402, 4409 and 4410, which have the host's fixed words. On the plugin's page only, never in the Plugins row, Activity or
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
  [the repo structure](v2-plugin-repo-structure.md) section 4. **(12-29, second)** Also
  `content/looks/`, `content/panels/` and `content/mfds/` with JSON documents, and
  `plugin.wasm` may be absent when `content` is the manifest's only capability (22.10).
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
  **(12-29)** With several plugins: one key pair for each plugin repository, and each row of the
  slot table names the keys that may sign its id (22.2).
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
  The one exception is the user's repair of a damaged file, below **(12-29)**.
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
  an error the slot treats as "every sandboxed plugin stopped" until the user repairs it
  (**12-29**, below; no read writes over it); a missing one is a fresh PC.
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

**Repair of a damaged file (12-29).** Owner's decision: it downloads a fresh official list,
checked in full as always, and changes nothing if that fails; blocks that are no longer on the
list are forgotten. Command `plugins_repair_stop_list`, no argument, answers the plugin list.
Code: `IndexState::rescue` and `replace_damaged` in the core, `Installer::repair_stop_list`.

- **Only a damaged file.** Asked for a file that reads, or for none, it refuses before any
  question: "not damaged. Nothing was changed." A file that cannot be opened (rights, a folder
  in its place) is not called damaged and is refused too. Neither is whole JSON with a **higher
  schema number**: a newer app wrote it (`StateError::Newer`), and its blocks are not this app's
  to drop; the answer is to update the app. The file is judged again after the dialog and the
  download, right before it is replaced.
- **The question** is a system dialog the backend opens, "Repair the plugin block list" with the
  button "Repair". It says what is forgotten, what stays, and that a failure changes nothing.
  The download starts after the yes.
- **The fresh list is the whole answer or nothing.** The same read as always (pinned repository
  id, caps, strict parse, 5 s). More than a normal read asks: every statement found must be
  accepted, and every id of a slot that the list names must have one, because the statements
  seen before are gone. Otherwise: "The official list could not be read."
- **Blocks that still read are kept.** When the damaged file is whole JSON (an unknown key, one
  bad field, a wrong order), each entry of `blocks` that passes every check by itself is kept
  beside the fresh ones. That is sound: an entry can only stop something, and a signed lift still
  lifts it. From text that is not whole JSON (cut off, zeros, over 4 MiB) nothing is
  picked, since nothing would say where an entry ends. At most 15,360 entries and 3 MiB of them
  are kept, those with the highest block ids: a file with more than the cap of 16,384 is damaged
  for that very reason, and without this rule no fresh list would ever fit beside its entries.
  What is dropped is only what the official list no longer has.
- **No statement is kept.** The file holds a statement's content without its signature, so a
  changed one cannot be told from a good one, and unlike a block it can do harm: `lifted` lets a
  blocked version run, and a counter that is too high would refuse every later statement for good.
- **The damaged file is kept** as `<data>/plugins/index-state.damaged.json`; the next repair
  replaces it, and nothing reads it. It is copied, not renamed: with no `index-state.json` the PC
  would count as a fresh one with no block, also after a crash in between. Of a file over 4 MiB
  only the first 4 MiB are copied, so that a huge one cannot fill the disk. The new file then takes
  the damaged one's place in one step.
- **Plugins stay stopped until then.** The damaged file stops them, and they are held as well
  while it is replaced. Then the consent of each that is blocked or unfit ends, held copies the
  list names are released, and only then may each start again by its state.
- **For the page** (S11, not written): `PluginList.packages.stop_list_damaged` says when to offer
  it. The package state is `stop_list_unreadable`, "the plugin block list on this PC does not
  read", where it was `list_too_old` with "connect to the internet once", which did not help.
  A list that a newer app wrote has its own state, `stop_list_newer`, "a newer version of StarOrg
  Codex wrote the plugin block list on this PC: update the app"; there is no button for it.
- **Residual.** Whoever controls the index repository, but no key, can hand a PC an older signed
  statement right after a repair, as to a fresh PC (section 13). The version floors in
  `installed.toml` stay and still refuse older packages. An entry that was changed and still
  reads stops too much; only a lift in a signed statement or in an app release ends that.
- Tests: `a_rescue_keeps_the_blocks_that_read_and_nothing_else`,
  `an_overfull_damaged_state_can_be_repaired`, `the_copy_of_a_huge_damaged_state_is_cut`,
  `only_a_damaged_state_is_replaced`, `a_damaged_state_that_cannot_be_kept_stays_in_its_place`
  (core); `a_damaged_stop_list_is_repaired_from_a_fresh_list`,
  `a_repair_that_cannot_finish_changes_nothing` (host);
  `a_damaged_stop_list_is_said_and_can_be_repaired` (app).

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
| `no_reopen_after_a_final_close` | after 1008, 4401, 4402, 4403, 4409 and 4410 every `ws_open` is refused, also from a new instance and after each host-made mode change; one case per way to lift the lock in section 9; a renewal lifts 4401 only and never resets the floor; 4402, 4409 and 4410 show the fixed text whatever reason the relay sent |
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
data and evaluation only, with no request, as `patch_repo.rs` is. **(12-29, second)** The same
holds for `rusqlite` and `libsqlite3-sys` (22.9.1): both names go on the `FORBIDDEN` list of
`no_http.rs` and into `cli-deps`.

## 17. Phases and tasks

**(12-29)** The rows S9 and S10 below are replaced by S9a, S9b, S9c, S9d, S10 and S10r of 22.7, with a
second feature `sandbox`; S19 depends on S9c. The rows are left as written for the record.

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
- **(12-29, second)** [Privacy](../../privacy.md): a row for a plugin's database (where it is,
  that it is not encrypted, not in the settings backup, kept or deleted at uninstall) and one
  for plugin values (this PC's windows only). [Content packs](../../content-packs.md) and
  [designer](../../telemetry-designer.md): items and values listed under "Plugin: <name>",
  "from <plugin>" on a panel's title line, "Plugin not installed". `THIRD_PARTY_NOTICES.md`
  for SQLite and its wrapper.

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
   file" for signed packages is cheap to add when someone needs it. **Reversed by the owner on
   2026-12-29** ("also ability for users to install plugins via zip"): in 2.3, for packages
   signed by a compiled-in key, section 22.6. A file that is unsigned or signed by someone else
   is not decided (22.8, question 8).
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

## 22. Amendment of 2026-12-29: several plugins, grants, install from a file

Owner, 2026-12-29: more sandboxed plugins follow the relay ("a few to add after"; which ones is
not said), "the sandbox should be able to allow things like log stream, network etc", three log
levels ("events, redacted, raw or something"), "raw logs with everything as an additional
grant", and "also ability for users to install plugins via zip". Assumed and not asked again:
they are the owner's own plugins, signed with a compiled-in key. **Whether third parties may
publish is not decided and not opened here** (questions at the end).

Nothing of this section is built. Where it differs from sections 1 to 21, this section rules.
Marked **(12-29)** where an older section points here. "p" is a proposal, as in section 7.

Corrected on the same day after a review of this section against the code: the account id line
and Proton paths in `redacted`, a file install that a plugin key alone could carry, one key for
several repositories, consent across updates, a total run time rule that stopped a plugin for
another one's load, a dead end between the floor's hash and the published file, places where
the tasks did not fit the code, the words and caps of the network grant, and the live-lines
rule. Named-host WebSocket, catalogue signals and switches for grants other than the log were
moved out of the first build (S9d; 22.8, question 5).

**Second amendment of the same day (22.9 to 22.13).** Owner, 2026-12-29, after the plan had
started: plugin data "maybe configurable default small up to 10gb max or something"; "for our
data storage maybe we have a sql db and plugins can use it too" (as an idea); "plugins should
also be able to add new cockpit layouts and themes and widgets". Worked in as: one SQLite file
for each plugin beside the small key-value store, no free-form files (22.9); cockpit content
as pack data inside the signed package (22.10); a plugin's own live values, kept off the signal
bus (22.11); memory counted as the engine really reserves it, and the engine review's rules for
the runner (22.12); one attack on all of it (22.13). The memory numbers and every number
marked p are the assistant's proposals, not the owner's. Where 22.9 to 22.13 differ from 22.1
to 22.8, they rule; each place that changed says "(12-29, second)".

### 22.1 Older rules this replaces

| Older rule | Where | Replaced by | Why |
|---|---|---|---|
| The sandbox carries one plugin; a single compiled-in slot | title, section 1 (first lines), section 5 "The slot" | A compiled-in **table** of slots, one row per plugin id; one generic runner (22.2) | More plugins follow; none of them should need relay code |
| "Catalogue signals, `hid`, `storage` and named-host `net` for sandboxed plugins" wait | section 1, "Not in 2.3"; section 19, last line | `net` (named hosts), `storage` and the new `log` are services of the sandbox (22.4). Catalogue `signals` and a named-host WebSocket are specified and built when a plugin needs them (S9d). `hid`, `publish`, `screen` still wait (22.4.6) | The owner asked for them |
| "Grant prompts per capability class" wait | section 1; section 19 | Every grant has its own line at install; the loud ones have their own confirm (22.5) | A log or network grant cannot hide in a list |
| "No third-party plugin reads `Game.log`" as the only rule for anything not compiled in | [framework](v2-plugin-framework.md) section 7 (lines 412-413); `game-log` stays a built-in-only `trusted` name | A sandboxed plugin signed by a compiled-in key may get the **host's** read of `Game.log` at one of three levels. It never opens the file. A plugin that is not signed by a compiled-in key still reads nothing of it | The owner asked for a log stream; the host tails, the plugin gets events |
| "The plugin never sees ... a catalogue signal or `Game.log`" | section 8, first line | True for a plugin without the `log` or `signals` grant, so for the relay as specified. With the grant: 22.4 | The same |
| R16 as the whole answer for named hosts ("R16 for named hosts" waits) | section 6, rows 1 and 2; section 19; [framework](v2-plugin-framework.md) lines 414-416 | R16 is **built** for named hosts and stays as strict as written (22.4.2). The framework's sentence stands | It was a waiting task, now it is S9b |
| "Of what a plugin wrote, only the stored token survives a stop" | section 4 | Also what it wrote to its own `storage`, when it holds that grant. The relay's ceiling has no `storage`, so for the relay nothing changes | Storage is a grant now |
| A grant list is all or nothing | section 5, rule 3 | The user picks the log level at install (the one asked or a lower one) and may lower it, switch it off or raise it later on the plugin's page, up to what the package asks (22.5). Switches for other single grants are a question (22.8) | A plugin that asks for much of the log should stay usable with less |
| `installed.toml` stores id, version, SHA-256 and the granted list | section 5, rule 3; S4 | Format 2: also where the package came from, whether the official list had it, who signed it, the grants switched off, and the SHA-256 beside the version of the floor (22.5). No shipped build has written format 1, so it is not read | Install from a file; the log switch |
| "Install from a file. Not in 2.3" | section 21, Open 4 | In 2.3, for packages signed by a compiled-in key (22.6) | Owner, 2026-12-29 |
| "Without a valid [statement] nothing is installed or updated" | section 13, "The signed statement" | Holds for an install from the index. A file may be installed on a PC that has no statement, and then it does not start before a read of the official list has shown that version with the same SHA-256 (22.6) | A file must install offline, and a plugin key alone must not be enough to run code |
| The download address and the notes link come "from the slot's compiled-in repository" (one repository, `RELAY_SOURCE`) | section 13; `crates/starorg-core/src/source/plugin_index.rs:54` | Each row of the slot table names its own repository | One source per plugin |
| "A plugin with a network capability stops connecting when no list could be read for 7 days ... (every sandboxed plugin of 2.3: the relay slot)" | section 14; `plugin_index.rs:996` | Judged per plugin on the grants that are **on**: `net`, `net_ws`, `user_origin` (22.3) | A plugin with no way out need not stop |
| Tasks S9 and S10, the feature `relay-plugin` for everything | section 17 | S9a, S9b, S9c, S9d, S10, S10r and a second feature `sandbox` (22.7) | The generic part is built and tested before the relay part |
| The version floor remembers only a version | section 13, "Update review"; `installed.rs` (`seen`) | It also remembers the SHA-256 of that version, so one version is one file for good (22.6) | A file install could otherwise bring other bytes under an old number |
| Any compiled-in plugin key verifies any plugin | section 12, "A new key pair"; `package.rs` (`PluginKeys`) | Each row of the slot table names the keys that may sign its id; one key pair for each plugin repository (22.2) | With several repositories the least careful one's release secret would otherwise sign the id with the widest ceiling |
| `net` names exact hosts | [framework](v2-plugin-framework.md) section 7; `manifest.rs` (`check_host`) | An entry may also be `host/prefix/`, and a host that many accounts share must have one (22.4.2) | A host name alone does not say who receives |
| `index-state.json` keeps blocks and statements | section 14, S5 | It also keeps what the last good read listed: per id the versions with size, SHA-256 and `yanked` (22.6) | A file install must know, also offline, whether its version is a published one |
| **(12-29, second)** A plugin's only store is the key-value file with a ceiling of 1 MiB; "a larger store ... is not designed here" | 22.4.3 as first written; 22.8, question 9 | The key-value file stays; beside it the grant `data`: one SQLite file for each plugin, 50 MiB (p) at install, raised only by the user, up to 10 GiB (22.9) | Owner, 2026-12-29 |
| **(12-29, second)** A plugin's storage is "removed on uninstall" (R5); "unless the user unticks it" | [host](v2-plugin-host.md), the rule list (R1, R4, R5); [threat model](v2-threat-model.md) T1; [repository structure](v2-plugin-repo-structure.md) section 6; 22.2 and 22.4.3 as first written | Uninstall asks: keep or delete, with no preset; kept data is listed with its size and Delete (22.9.5) | Data can now be large and months old; losing it to a reinstall would be the app's doing |
| **(12-29, second)** "No SQLite" for run history; `statsdb.py` never ported | [sc-telemetry-port.md](sc-telemetry-port.md), "Never port" and decision 15 | Stands for what is built. SQLite is no longer ruled out as a dependency; the app's own history may move to a file of its own in a later task (22.9.7) | Plugins get a database; the owner named one for the app's data too |
| **(12-29, second)** A package holds `plugin.toml`, `plugin.wasm`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, an optional icon; 16 files; `plugin.wasm` always | section 12; section 7, "Package" | Also `content/` with looks, panels and layouts; 32 files, 8 MiB unpacked; `plugin.wasm` may be absent when `content` is the only capability (22.10) | Owner, 2026-12-29: layouts, themes and widgets from plugins |
| **(12-29, second)** `publish` as the only way for a plugin to give values, refused in packages | 22.4.6; [framework](v2-plugin-framework.md) section 7 | `publish` stays refused. New key `values`: the plugin's own values under `plugin.<slug>.`, never on the bus, shown on this PC's windows only (22.11) | A widget from a plugin needs something to show; owning a catalogue family is far more than that |
| **(12-29, second)** A row's memory is 32 MiB when not said; the caps of all rows add up to at most 256 MiB | 22.2 as first written | 16 MiB when not said, up to 64 MiB when the row allows and the manifest asks; a row is charged twice its memory cap plus 13 times its module cap, and the charges add up to at most 256 MiB (22.12) | The engine's review: the host buffer and the translated code are real memory too |
| **(12-29, second)** "only the app and the plugin host may depend on [`starorg-plugin-api`]" | section 9 | Also `starorg-plugin-wasm` (`AGENTS.md`) | Out of date since S2 |

Not replaced: the interface rule ("a sandboxed plugin calls nothing"), the engine and its limits,
the package format and its reader, the signature rule, the stop list, the update review, the
Store constant, and everything about the relay (sections 8 to 11) for the relay.

### 22.2 Several plugins

**What assumes one plugin or the relay today** (read on 2026-12-29)

| Where | What | Change |
|---|---|---|
| Spec sections 1, 5 | one slot, one stub | the slot table below |
| Spec section 4, `crates/starorg-plugin-api/src/wasm/` (`event.rs`, `action.rs`, `lists.rs`) | `start` always carries `mode`, `settings {room, name?, room_id?}` and `secrets {token?, pass?, invite?}`; the stop reasons, status reasons and sign-in errors are the relay's; `secret_set` knows only `token`; `http_post` knows two relay routes | These become the **relay profile**: fields and values a plugin gets only with `shared`, `user_origin`, `sign_in`, `secrets` or `team`. In `start`, `mode`, `settings` and `secrets` become optional and are absent without those keys; `grants` (the grants that are on) is added. The relay's fixtures do not change. A minor of api `"1"` |
| `crates/starorg-plugin-net` | `check_target`, `PostService`, `WsService`, `RoomCheck` take a `RelayAddress`; the path `/ws`, the two POST routes and the final-close lock keyed by address and room | `check_target` takes a plain target (host, port, secure) that a `RelayAddress` converts to; the relay-shaped services stay as they are and are used only by the relay adapter. Generic: `classify`, `Resolve`, `Policy`, `Checked`, the rate window |
| `crates/starorg-plugin-host/src/team_input.rs`, `starorg-share` | the team, the filter, groups, the join link | relay adapter only; no change |
| `crates/starorg-core/src/source/plugin_index.rs` | `RELAY_SOURCE` is the one `PluginSource`; the `ListTooOld` comment | the source moves into the slot table; `IndexState`, the statements, the blocks and `MIN_AT_BUILD` are keyed by plugin id already |
| `crates/starorg-plugin-host/src/installed.rs`, `package.rs`, `storage.rs`, `ceiling.rs` | already keyed by id (`BTreeMap<PluginId, _>`, one `.kv` file per id, a ceiling per stub) | new fields only (22.5), and a reader entry without an index row (22.6) |
| `app/src-tauri/src/plugins/` | `RELAY_ID`, the count test of 10, `plugins/relay/` | the slot table registers one stub per row; the count test counts built-ins plus rows |
| Spec section 13, "What ends sharing" | writes `[relay_plugin]` | a hook of the relay adapter, called by the generic install code for that id only |
| Spec section 17 | `plugins/relay_slot/`, feature `relay-plugin` | 22.7 |

**The slot table.** `SANDBOX_SLOTS`, compiled in: one row per plugin the app knows. The order of
the rows is their rank: an earlier row goes first when run time is short (limits below). The
relay is the first row.

| Field | Meaning |
|---|---|
| `id` | the plugin id, under `tools.starorg.` |
| `stub` | a `plugin.toml` text: name, description, party, kind, `depends`, and the capabilities, which are the **ceiling** of this id |
| `source` | owner and repository of its releases (today's `PluginSource`) |
| `keys` | the minisign public keys that may sign a package of this id: a current one and a spare. A signature by a key of another row is refused like one by an unknown key |
| `adapter` | `None`, or `Relay`: host code that only this plugin has |
| `memory` | its memory cap: at most 64 MiB; **16 MiB (p)** when not said **(12-29, second;** was 32 MiB; a manifest may ask up to it with `memory`, 22.12**)** |
| `wasm` | **(12-29, second)** the largest `plugin.wasm` of this id: at most 4 MiB; 1 MiB (p) when not said (22.12) |
| `sent_per_day` | how much it may send to named hosts in a day (22.4.2): 4 MiB (p) when not said, at most 64 MiB |

- Every row is registered like a built-in with its stub, and its code is the same generic
  runner. The registry stays sealed at start with the same ids in every build; `register_loaded`
  is still not needed. The count test becomes "built-ins plus rows".
- **A new plugin is one row and one stub file. No Rust code**, unless it needs host work nobody
  has yet (then that work is a service, 22.4, not plugin code).
- **The relay is one adapter**: the feed gate and modes, the user-typed address, sign-in, the
  secrets of an address, the room id, the team, Need help, the session (S19) and what ends
  sharing. All of it is behind `adapter = Relay` and the feature `relay-plugin`. The runner does
  not know the word relay.
- **One key pair for each plugin repository.** Section 12 has one pair for the relay's
  repository. With several repositories one shared private key would sit in every repository's
  release secrets, and the least careful one could sign a package for the id with the widest
  ceiling. So a row names its own keys, no key is in two rows (test), and each private spare
  stays offline. `Signer` carries the key id that verified. Test:
  `key_of_one_slot_does_not_sign_another`.
- **Rules for writing a row** (checked by tests over the table, since the table is the review):
  at most 8 rows; the memory **charges** of all rows add up to at most 256 MiB **(12-29,
  second:** a row's charge is twice its memory cap plus 13 times its module cap, plus 4 MiB
  with `data`; 22.12**)**; a `net` host that many accounts share has a path prefix (22.4.2); no
  key is in two rows; a row with `values` has a last id part that is a value namespace and that
  no other row has (22.11).

**How an id gets its ceiling.** Two ways were weighed.

| | Compiled in (the table) | Carried by something a plugin key signs (the statement, or the package itself) |
|---|---|---|
| Who must agree | two keys: the app's release key (the ceiling is in the app) and the plugin key (the package) | one key: the plugin key signs both the package and its ceiling, so the ceiling checks nothing |
| A stolen plugin key | gets, for each id, at most what the app already allows that id | gets every capability up to a general maximum, on a new id of its choosing |
| A new plugin | needs an app release that names it | needs no app release |
| Host work | none beyond the table | the general loader: ids not known at build, a registry that is not sealed, rows the window has never seen, and still a compiled-in maximum |
| Install from a file, offline | the ceiling is on the PC | the ceiling must travel in the file, signed by the same key as the file |

**Recommended: compiled in.** A new plugin of the owner's ships with the app release that names
it; a file for an id this app does not know is refused with "This version of StarOrg Codex does
not know this plugin. Update the app." The other way is the later general loader (section 5,
last bullet) and belongs to the question of third parties.

**One instance per id.** The app holds a map from plugin id to a runner. Each runner has its own
thread, its own engine instance, its own event queue, its own budgets, its own service objects
and its own rate windows. Nothing is shared between two runners except the read-only slot table,
the stop-list state and the sources they subscribe to (the telemetry feed, the log tap, the
signal bus), each of which hands every runner its own bounded queue.

**Limits.** Section 7 holds per plugin, unchanged: a plugin is `Failed` only for what it does
itself. New, in total (all p):

| What | Limit | Over it |
|---|---|---|
| Rows in the slot table | 8 | a test over the table fails; nothing to decide while the app runs |
| Memory charges of all rows, added up **(12-29, second:** charge as in 22.12, not the bare cap**)** | 256 MiB | the same test. Every row can therefore always start: there is no "full" state |
| Guest run time of all plugins | 4 s in any 10 s | **nobody fails.** No further event is delivered until the window has room; then the earliest row of the table goes first. Waiting events sit in their own queues, which drop and count when full. The wait is not part of a call's deadline. A plugin inside its own 2 s is never `Failed` because others were busy |
| Named-host requests in flight | 16 | the request is refused (`http_failed`, `rate_limited`); nobody is stopped |
| Log lines waiting, all plugins | 16 MiB | the oldest batch of the plugin that holds the most is dropped and counted |

**Failure isolation.** Each has a test with two plugins (22.7).

- A trap, a budget overrun or a refused answer fails that id only. No `stop` is sent to it; its
  sockets close, its queues are dropped, its storage stays.
- A panic in host code on a runner's thread is caught at the thread's edge and becomes `Failed`
  for that id. The other runners and the app go on.
- A slow or dead plugin never holds a source back: every source drops into a full queue and
  counts, it does not wait.
- A block, a failed hash check, an update or an uninstall of one id touches only that id's
  package, grants, storage and secrets.
- A plugin never sees an event of another plugin, and no action names another plugin. `depends`
  of a package may name only built-ins that its stub names (the existing ceiling rule), never
  another sandboxed plugin, in 2.3.
- One thing stops all: a damaged `index-state.json` (section 14, S5) or a damaged
  `installed.toml` (22.5), because then no block or floor can be ruled out. The user can repair
  the first (section 14, "Repair of a damaged file") and start the second anew.
- **Residual: two plugins can signal each other by timing.** They share the total run time
  window and the totals of requests and log lines, so one that reads the log and has no way out
  could, slowly, pass bits to one that has a way out and no log, and neither shows the louder
  line of 22.5. It needs both packages to be hostile, which with one key pair per row means two
  stolen keys or the owner's account. Kept small by: no event tells a plugin about the totals
  or about another plugin, and timers are not finer than 50 ms. Not closed.

**Storage and secrets by id.** Storage is `<data>/plugins/storage/<id>.kv` (the existing file
per id of `storage.rs`, capped by the grant). A secret's name in the system keyring is made by
the host from the plugin id, a scope and the secret's name; the scope is the user-typed address
for the relay adapter. No action can name another id. Uninstall removes that id's package,
grants and secrets. **(12-29, second)** Its saved data (the key-value file and the database of
22.9, `<data>/plugins/data/<id>/`) is kept or deleted as the user answers at uninstall; there
is no preset (22.9.5). This replaces "unless the user unticks it".

### 22.3 The stop list with several plugins

Unchanged in how it is read and stored. Evaluated per plugin id and version, as S5 built it.

- "List too old" (7 days, section 14) stops a plugin whose grants that are **on** include `net`,
  `net_ws` or `user_origin`. It is stopped as a whole, not only its network, so it cannot gather
  for later. A plugin with no such grant goes on: it has no way to send.
- A block stops any plugin, with or without network.
- Residual: a plugin with no network grant on a PC that never reaches GitHub is reached by a
  block only through `BLOCKED_AT_BUILD` in an app release.

### 22.4 Grants as services

The rule of section 4 holds: **no host function**. A request is an action; its result is an
event. Every service checks the grant on every action and before every event it sends; the
runner checks it once more by the action's type before the service sees it. A denial is dropped
and counted.

New manifest keys and forms, a minor of api `"1"` (the others exist):

```toml
[capabilities]
log     = "events"                        # new: "events", "redacted" or "raw"; absent: no log
net     = ["api.example.org",             # exists: an exact host name, HTTPS on 443
           "hooks.example.com/in/abc/"]   # new form: a host and a path prefix
storage = "64KiB"                         # exists
net_ws  = ["live.example.org"]            # new, specified here, built later (S9d)
signals = ["ship.*"]                      # exists; for sandboxed plugins built later (S9d)
# (12-29, second)
data        = "200MiB"                    # new: a database of its own (22.9); the size it would like
data_schema = 3                           # new: the highest schema number the package knows
values      = 4                           # new: its own live values, declared in [values.*] (22.11)
content     = ["looks", "panels", "mfds"] # new: cockpit content in the package (22.10)
memory      = "64MiB"                     # new: more than 16 MiB of memory, up to the row's cap (22.12)
```

**(12-29, second) Grant names kept for these, so that the runner (S9a) knows them from its
first build:** `data:<bytes>`, `values:<count>`, `content:<kinds joined by +>`,
`memory:<bytes>`. `content` and `memory` gate no action: they are stored for the review of an
update. Which grant an action needs is said beside the action's type in `starorg-plugin-api`
(one function over the action enum), and the gate reads it from there, so a later service adds
its actions and its row without a change to the runner.

All of them are first-party only in 2.3 by the rule of section 5 (signed by a key of the id's
row, within the id's ceiling). `Rule::ALL` grows by `Log` now and by `NetWs` with S9d; until
S9d a package with `net_ws` or `signals` is refused, because no stub has them in its ceiling.
There is no key for old logs yet (22.4.1); a manifest that has one is refused as an unknown key.

**Built now and later.** The owner asked for "log stream, network etc"; no second plugin is
named yet (22.8). S9b builds what that sentence names and what storing needs: the log at three
levels, `net_request` and storage. Named-host WebSocket and catalogue signals are specified
below so that the interface has their place, and are built by S9d when a row needs them.

#### 22.4.1 The `Game.log` stream

**The host tails.** The telemetry plugin's reader (`starorg-telemetry`, `gamelog::tail::Tail` and
`GameLog`) stays the only code that opens the file. A plugin with `log` depends on
`tools.starorg.telemetry` and on Game.log reading being on; the host does not turn it on for a
plugin. Off: the plugin's row says so and no log event comes.

**Three levels, one key.** A manifest asks for one. The user picks that one or a lower one at
install. A higher level is reached only on the plugin's page, by the user, with the confirm of
22.5: never by an update, never because a lower one was approved.

| Level | Name in the window | What the plugin gets | Install line |
|---|---|---|---|
| `events` | Game events | `log_events`: what the reader already makes of the lines: the kind of event, its log time and its typed fields (`EventKind`, `EventData`: ship class names, counts, the kind of zone, a station name for refinery work, an arena mode and map, the kind of injury). **No line, no detail text, no handle, no id, no address, no shard** | "Game events: this plugin is told what happens in your game (a ship arrives, you respawn, a zone notice), with ship types and place names. No player names and no ids." |
| `redacted` | Game log with player names | `log_events`, and `log_lines`: each new time-stamped line of `Game.log` after the host removed what is listed below | "Game log with player names: this plugin reads the lines the game writes to its log. **Your handle, other players' names and in-game ids stay in.** StarOrg Codex removes what it recognises as sign-in data, network addresses, account ids and file paths, and leaves out the start of the log with this PC's details. The log's format is the game's and changes; a new kind of line can carry something that is not recognised." |
| `raw` | Complete game log | `log_events`, and `log_lines` with the line as written | "Complete game log: this plugin reads the lines of the game's log **with nothing removed**. That includes the address of the game server you are on, your account id, your handle and character ids, other players' names and ids, session ids, and the details of this PC the game writes there (hardware, system version, file paths with your user name). If the game ever writes a sign-in secret to its log, this plugin gets it too. Very long lines are shortened and lines can be skipped when there are too many." With its own confirm (22.5) |

`raw` is never implied by `redacted`.

**What the lines carry** (from the parsers, not from a full survey). `gamelog/session.rs` says
the lines hold the server address and port and the `@session` and `@env_session` ids, which the
reader never keeps, and a login line with the handle. `people.rs` reads handles, a `geid`
(character or entity id) beside a name, party leader names, the owner of a destroyed vehicle and
the killer's name and id. `stints.rs` reads a `node_id`. `starorg-core` `blueprints/logscan.rs`
reads the login line `... - geid 1001 - accountId 77 - name Test_Pilot - state ...`: the account
id stands as **key, space, value**. The header of the file is written at game start and holds
system details and the `Executable:` path, which under Proton reads `Z:\home\<login>\...`. A
count over 40 of the owner's own logs (kinds only, no value kept) found a server address with
port in all of them, an account id, a nickname and character ids in all of them, and no token,
bearer value, e-mail address or Windows user folder by simple patterns. **That is a sample of
one PC and some game versions, not a guarantee**; the install words above are written for the
case that it does not hold.

**(12-29, after S9b)** A run of the built rules over the same logs, counts only, found two
faults, both corrected below: the account id also stands where no key names it (`Subscribing
player 1234567 to contacts topics`, about twice a log), and the player's own handle was
removed from every line where this PC's user has the same name.

**What `redacted` sends, and what it removes.** One pure function in the host,
`gamelog::redact::redact(line, known, learned) -> Option<CleanLine>`; `known` is the OS user
name and the computer name, which the caller reads from the environment once. **(12-29, after
S9b)** `learned` is what this log said up to and in this line (below); the caller asks the
`RawLine` for its clean form (`RawLine::clean`), which brings it along.

Not sent at all at this level (counted in `held_back`, never an error):

- **(12-29, after S9b; corrected)** the start of the log, stamped or not: every line from the
  first one, or from `Log started on`, up to the first line of a login or a loaded level
  (`START_ENDS` in `gamelog/mod.rs`; that line itself is sent). The PC's details stand there,
  and the game puts its time stamp on many of them, so a missing stamp does not tell the
  header. In 39 of 40 real logs the line that ended it was the character's login line, which also names the account id; the
  other log had no login. A log with none of those lines sends nothing at this level, and only
  `held_back` rises;
- a line that does not start with the game's time stamp (`<2026-01-02T03:04:05.000Z>`): the
  unstamped part of the header, and every continuation line of a value that runs over several
  lines, which a line-by-line rule cannot clean;
- a line longer than 4096 bytes (a cut could split a value so that the rest is not recognised).

Removed from a line that is sent, in this order. Each match is replaced by a fixed marker, so
the line keeps its shape. A **value of a key** means, for every row: `key=value`, `key: value`,
`key[value]`, `key "value"`, `"key": "value"` (JSON), and the bare form the game uses,
`key value`: the key, spaces, then one word up to a space, ` - `, a comma or the end of the
line. Keys match in any case and as part of a longer word (`accountId` holds `account`).
**(12-29, after S9b)** A key may have several parts (`session-id`, `account.main`); where only
an earlier part is a key, it needs an id word at the end or a sign after it (`:`, `=`, a
bracket). Up to three id words after a key belong to it (`Account Id: 7`, `auth code 7`,
`Session ID [7]`), and `user` is a key only with one (`User ID`). The short address keys
(`port`, `ip`, `host`, `server`) count only as a part of their own, because `ship` and `report`
hold them. A name that follows a key as `handle[...]`, `nickname=` or `player[...]` is not its
value.

| # | Removed | How it is found | Marker |
|---|---|---|---|
| 1 | Sign-in data | a JWT shape (three base64url parts); what follows `Bearer`; the value of a key whose name contains `token`, `ticket`, `auth`, `session`, `password`, `passwd`, `secret`, `cookie`, `jwt`, `sso` or `credential`; `@session` and `@env_session` values; an e-mail address; any unbroken run of 32 or more base64 or hex characters **(12-29, after S9b:** except one with `_`, `-` or `/` in which every part reads as a word, a number or a short mix, as ship and entity names do; about 1 in 3,000 random 32-character tokens passes as one when no key stands before it**)**; any UUID | `[removed:sign-in]`, `[removed:code]` |
| 2 | Network addresses | a word that the standard library parses as an IPv4 or IPv6 address, alone, in brackets or with a port **(12-29, after S9b:** also an IPv6 address with a port and no brackets, and `a.b.c.d.port`**)**; a MAC address; a whole URL (with its path and query); a `host.name:port` pair; the value of a key named `port`, `ip`, `addr`, `address`, `host`, `hostname`, `endpoint` or `server` | `[removed:address]` |
| 3 | Account ids | the value of a key whose name contains `account`, `acct`, `userid`, `user_id`, `citizen` or `customer`. **(12-29, after S9b)** Also the number after `player`, `user` or `friend` where the word before is a form of `subscribe`; and every number equal to an account id this log has named (below) | `[removed:account]` |
| 4 | File paths and this PC's names | every file path, whole: a drive letter with `\` or `/` (`C:\...`, `Z:/...`), a path that starts with `\\`, a path that starts with `/` and has two or more parts; it ends at a quote, a bracket or the end of the line, so a folder name with a space goes too. Then every word equal to a name in `known` (3 characters or more, any case) **(12-29, after S9b:** except the player's own handle, below**)** | `[removed:path]`, `[removed:user]` |

What it does **not** remove, on the owner's word ("may still name players should be allowed"):
handles and nicknames, yours and others'; in-game ids of characters, ships and other entities
(`geid`); place and ship names; shard and region names. Whether `geid` values should go as well
is a question at the end; the brief keeps them.

**(12-29, after S9b) What a log teaches.** `GameLog` keeps, for the current log and also
without a tap (a plugin may start long after the login), the account ids and the player's own
handle, as hashes with a key of this run: they are only compared, no value is kept, and `Debug`
prints how many there are. A new log forgets them.

- *Account id.* Learned from the value of a key that names one (`accountId`, `Account Number`,
  `account`, `userId`, `citizenId`, `customerId`; not `accountBalance`), when it is a number of
  4 to 20 digits. From that line on the same number goes wherever it stands with no digit next
  to it. **Before that line** only the key and the `subscribe` form are known. In the real logs
  nothing is sent before it, because the same line ends the held start; a game version that
  names the id later, or an id of 1 to 3 digits, is not covered. Lines already sent cannot be
  taken back.
- *Your handle.* Learned from the login lines the reader already knows as yours, at their fixed
  place. Where it equals a name in `known`, it stays when it is spelled exactly as the handle.
  It still goes in a path; beside a slash; as part of a longer name with `-`; before `@` or a
  network ending (`.local`, `.lan`); after a key such as `USERNAME`, `USER=`, `User Name`,
  `COMPUTERNAME`, `Computer` or `machine`; in any other spelling; and in every line before the
  handle is known.
  **What cannot be told:** the name of the PC's user in the exact spelling of the handle at any
  other place (`for user 'Name'`, a bare word). It then stays, as the handle does. The other
  way round, a handle in one of the places above goes.

It removes too much rather than too little: the bare form takes the word after `Authority` or
`session`, and a place name after `server` goes. That is accepted and said in the plugin
author's notes; `events` carries the typed facts.

How it is written: **no pattern library** (the workspace has none, and `starorg-telemetry` is
linked by the CLI). One pass splits the line into words and separators; each rule looks at
words and their neighbours. Addresses are recognised by `std::net` parsers, not by a grammar of
our own. Work is linear in the line's length, and the length is capped at 4096.

It is a list of patterns over a format the app does not own, so it can miss. Rules that keep
that honest:

- the install line says "what it recognises";
- the function is idempotent and total (no input panics it; bytes that are not UTF-8 are
  replaced first);
- **one fixture for every line shape a parser reads.** For each line that a file under
  `gamelog/` (**(12-29, after S9b)** all of them but `mock.rs`, `redact.rs` and `tail.rs`; a new
  file fails a test until it is named) or `logscan.rs` parses, the fixtures hold a line of that shape with
  made-up values, copied in shape from that parser's own tests, and the test asserts that every
  field the parser treats as an address, a port, a session id, an account id or a path is gone,
  and that the handle and the `geid` stay. A new parser line without a fixture fails a count
  test;
- one test plants a made-up value of each kind in each form, the bare form and both slashes
  among them, and asserts none is in the output;
- a line can only become a `CleanLine` through this function (below).

**Two types, cleaned once.** The tap hands out `RawLine`. The log service of a plugin at
`redacted` turns each (**(12-29, after S9b)** after the held start) into a `CleanLine` at once and queues only those; a service at `raw`
queues `RawLine`. No function turns a `CleanLine` queue into a raw one or sends a `RawLine` at
level `redacted`: the level is fixed when the instance starts, and a change of level ends the
instance, which drops its queue before the next one starts.

**What the host itself never does with a line** (any level): write it, or a part of it, to its
own log, the diagnostics text, an error, the audit list or Activity. Both line types print only
a length in `Debug`; errors about the log service are fixed texts; the audit list counts
batches, lines, dropped, cut, held back and old. Test: a marker planted in fed lines is in none
of them.

**Delivery.** No action is needed: with the grant on, events start after `start`.

| Event | Fields | Body |
|---|---|---|
| `log_events` | `seq`, `dropped`, `items[]` of `{kind, t_ms?, data?}` (at most 64 an event) | none |
| `log_lines` | `level` (`redacted` or `raw`), `seq`, `lines`, `dropped`, `cut`, `held_back` | the lines, joined by a line feed, UTF-8 |
| **(12-30)** `game` | `running`: the game was started or closed (22.15.6) | none |

- A batch is at most 256 lines and 256 KiB (so the 250 ms deadline of section 7 holds); at most
  4 batches a second; at most 8 batches wait for a plugin. Over that the oldest waiting batch is
  dropped and its line count is in `dropped` of the next event. At `raw` a line longer than
  4096 bytes is cut there and counted in `cut`. Counts only, never text.
- **Live lines only, judged by the line's own time stamp.** The reader reads an existing
  `Game.log` from its start when it first opens it, and after the file was away for a moment
  (a network drive, a restore, a change of channel folder) it starts at the first byte again
  and cannot tell that from a new game start (`tail.rs`, `gone`). So nothing rests on what the
  reader thinks. Each instance keeps a mark: the later of its own start time and the newest
  time stamp it has sent. **A line is sent only when its time stamp is not more than 5 s (p)
  older than the mark.** A line without a time stamp follows the stamped line before it in the
  same file. The lines before the first stamped line of a file (the header) are held, at most
  512 lines and 64 KiB, until that first stamped line decides for them; at `raw` they are then
  sent, at `redacted` never, and neither are the stamped lines of the log's start (above). The same verdict holds for the `log_events` items of a line. What
  is not sent is counted as old in the audit list.
  What follows: an old log read from its start, the same file read again, or last week's log of
  another channel sends nothing; a new game start is live from its header; up to 5 s of lines
  can come twice after a re-read; a PC clock set back holds lines until it has caught up (safe
  side). The log's stamps and the host's clock are both UTC from the same PC.
- **Old logs** (`logbackups/`, and the part of the current file from before the start) need a
  further grant with its own line. It is named here (`log_history`) and not built or parsed.
- The mock and a replay never feed the log service.
- A change of level, or the grant switched off, ends the instance (section 4, "Restart instead
  of trust"). What a plugin wrote to its own storage before stays; the install line of
  `storage` says so when both are asked.

Host work: a tap on `GameLog` beside the mission hook (`LineHook` gets no session lines and no
time stamp, so it does not serve): every complete line as read, the events of each line, and
the reset the reader already reports when it starts a file from its first byte. `tail.rs` does
not change. The tap is set only while a running plugin holds `log`.

#### 22.4.2 Network to named hosts

Built on `starorg-plugin-net`: the address check, the checked connection with the typed name for
TLS, no proxy, no cookie store, the rate window.

**A grant names a host, or a host and a path prefix.** `net = ["host"]` or
`net = ["host/prefix/"]`. The prefix starts and ends with `/`, is at most 128 bytes of visible
ASCII and has no `%`, `?`, `#`, `\`, `//` or `..`. A host name alone says where a request goes,
not **who** receives it: on a host that many accounts share (a chat service's webhooks, a code
host's API, a storage bucket, a worker or page host) the path decides that. So: the host keeps
a compiled-in list of such hosts and suffixes (`SHARED_HOSTS`), a stub that names one of them
without a prefix fails a test over the slot table, and a package cannot ask for less prefix
than its ceiling has. The grant string is `net:host` or `net:host/prefix/`.

| Action | Fields | Host checks |
|---|---|---|
| `net_request` | `id`, `host`, `method` (`GET` or `POST`), `path` (starts with `/`, at most 2048 bytes, visible ASCII), `content_type?` (`application/json` or `text/plain`), `authorization?` (at most 4096 bytes, visible ASCII), `body?` (text, at most 64 KiB; with it the answer's cap of section 7 is 256 KiB for this plugin, as today) | `host` is exactly the host of a granted `net` entry and `path` starts with that entry's prefix; a path with `/../`, `/./`, `//`, `\`, `%2e`, `%2f` or `%5c` (any case) is refused, so nothing a server might fold can leave the prefix; scheme `https`, port 443, nothing else can be said; no other header; rate, count and size below |

| Event | Fields | Body |
|---|---|---|
| `http` | `id`, `status` (as today) | the answer, at most 1 MiB (p) |
| `http_failed` | `id`, `class` (today's closed list) | none |

- **Address class on every connection** (R16, enforcement point 4, as written): the name is
  looked up by the host; if **any** answer is loopback, private, link-local, unspecified,
  multicast, reserved, an IPv4-mapped or translated IPv6 address, or a 6to4 (`2002::/16`) or
  Teredo (`2001::/32`) address, nothing is connected (`address_refused`). Today's
  `classify_v6` calls the last two public; the strict mode for named hosts refuses them
  whatever IPv4 address they wrap. There is no confirm that opens these for a named host. The
  socket goes to an address that was checked.
- **Redirects are refused** (`http_failed`, `redirect`), as for the relay's POSTs. A plugin names
  the final host in its manifest. Keeping a redirect inside the named hosts, with the check on
  every hop, is possible later; nothing needs it yet.
- **Limits per plugin** (p): 30 requests a minute, 4 in flight, 20 s each. Over a limit:
  `rate_limited`.
- **Sent a day**: the row's `sent_per_day`, 4 MiB (p) when not said. It counts every byte the
  host writes for this plugin after TLS: the request line with the path, every header with the
  `authorization` value, the body (and with S9d every WebSocket frame). A complete raw log of a
  long day is larger than 4 MiB, so the cap is a bound for a log plugin too, and a row that
  needs more says so in the table, where it is reviewed. The count is kept per id and UTC day
  in `<data>/plugins/usage/<id>.json`, written at most every 10 s and at every stop, read at
  start. A restart, a failure, a grant change, an update and an uninstall followed by an
  install do not reset it. A file that does not read counts as "used up for today". Over it:
  `rate_limited` until the next UTC day. The plugin's page shows "sent today" and the cap.
- The user-typed address stays its own grant (`user_origin`) with its own rules (sections 6
  and 9). `net` cannot name it and `net_request` cannot reach it unless the manifest names that
  host, and then only if it is public.
- The stop list is part of holding `net` or `net_ws` (22.3), and the install dialog says so.

Install line, one for each entry: "Internet: this plugin can send to and read from whoever
receives at `api.example.org`" (with a prefix: "... at `hooks.example.com`, only under
`/in/abc/`"). "StarOrg Codex does not check what it sends. It limits how often and how much:
4 MiB a day."

**Named-host WebSocket (`net_ws`), specified, built by S9d.** Actions `net_ws_open {conn (0 or
1), host, path}`, `net_ws_send {conn, text}` (text only, 64 KiB, 60 a second), `net_ws_close
{conn}`; events `net_ws_opened {conn}`, `net_ws_closed {conn, code?, reason}` (cleaned, 120
characters), `net_ws_text {conn}` with the message as body, at most 1 MiB. `wss`, port 443; the
grant, the prefix and the path rules are those of `net_request`; the handshake sends no
subprotocol, no extension and no header a plugin chose; a 3xx answer to the handshake is
`net_ws_closed`, never followed; 2 sockets a plugin, 8 in total; the reconnect floor of section
7; every frame counts toward "sent a day"; the same strict address check.

#### 22.4.3 Storage

`storage = "64KiB"`: the existing per-id file. Actions `store_set {key, value}`,
`store_delete {key}`, `store_get {id, key}`, `store_list {id}`; events `store_value {id, key,
value?}`, `store_keys {id, keys}`, `store_failed {id?, class}` (`full`, `bad_key`, `io`,
`rate_limited`). Keys and values by today's rules (`check_key`, no control character). It
survives a stop and an update; at uninstall the user is asked whether to keep it **(12-29,
second;** 22.9.5**)**. Install
line: "Saved data: this plugin can keep up to 64 KiB on this PC, also between runs."

The file is rewritten whole and synced at every write (`storage.rs`), and the manifest's cap is
16 MiB, so a plugin that writes as fast as it may could wear a disk. Therefore:

- the service keeps the plugin's map in memory and writes the file only when something changed,
  at most once in 5 s (p) and at every stop. A `store_set` of the value a key already has
  writes nothing. A crash of the app can lose the last 5 s;
- 30 `store_set` or `store_delete` a minute (p) and 512 file writes a day (p), counted in the
  usage file of 22.4.2; over either: `store_failed`, `rate_limited`. **(12-29, after S9b)** The
  same class answers a `store_get` or `store_list` whose answer does not fit the 8 MiB that may
  wait for the plugin;
- **a row's ceiling for `storage` is at most 1 MiB (p)** while the store is this file (test
  over the table). With the caps above that is at most 512 MiB written a day.

**(12-29, second)** A larger store is the grant `data`: one SQLite file for each plugin, with
a size the user sets (22.9). This file stays what it is, for settings and small state, and its
ceiling stays 1 MiB.

#### 22.4.4 Catalogue signals (specified, built by S9d)

`signals = [...]` as built-ins use it: wildcards for the plain families, identity signals only
named one by one, the game as the only source in a package. Event `sig {values}`: the changed
signals since the last one, latest wins, at most 4 a second (p). One install line for the plain
ones ("Live values: ship, flight, ..."), and **one line for each identity signal** by its name
in plain words ("Your handle", "Your shard", "Where you are"). Host work: a subscription of the
runner to the signal bus through the same selector the built-ins get.

#### 22.4.5 What counts as player data

For the louder line of 22.5: `log` at any level, an identity signal, `shared`, `team`. What
counts as a way out: `net`, `net_ws`, `user_origin`.

#### 22.4.6 `hid`, `publish`, `screen`: host work each would need (not built)

| Key | Host work before a sandboxed plugin could have it |
|---|---|
| `hid` | a device service: the device chosen by the user in host UI; feature reports checked against the granted vendor, usage page and report ids on every write; the flash-write report refused whatever is granted; rate caps; input reports as events. And an answer to the open point of the framework's section 6: a sandboxed input driver can fake a hardware event |
| `publish` | per-family ownership so two plugins cannot fill one signal; every value checked against the catalogue's type and range; rate caps; a mark on the value that it came from a plugin, which the bridge, the overlay and the relay's filter must honour, since a published value can leave the PC through them. Today a package with `publish` is refused whatever the stub says, and that stays. **(12-29, second)** A plugin's **own** values, under its own namespace and never on the bus, are the separate key `values` (22.11); it needs none of this row's work because such a value reaches nothing that acts or leaves |
| `screen` | capture by the host, of regions the host defines, with reading done in the host so that no picture reaches the plugin (a picture can show chat and names); a capture permission in the window. It stays refused for everything (R37) |

### 22.5 Grants: asked, stored, checked, switched

**Asked at install.** The review lists one line for each grant, in the words of 22.4, built by
the host from the manifest's keys. No word comes from the package or the index. The name and the
description are the stub's. For `log` the user picks the level: the one asked, a lower one, or
none.

**The louder line.** When the grants that would be on hold player data and a way out (22.4.5),
the review starts with its own boxed line, before the list: "**This plugin can read** <what>
**and can send to** <hosts, or 'the address you enter'>. **What it reads can leave this PC.**"
<what> is spelled out, never a level name: for `redacted` "the game's log with your handle,
other players' names and in-game ids"; for `raw` "the complete game log, with your server
address and account id, your handle and other players' names and ids"; for an identity signal
its plain name.

**Who confirms: the backend, in a system dialog.** The app's rule for file dialogs holds here
(`capabilities/default.json`: dialogs are opened from Rust, the window has no dialog
permission). `install` takes the ticket and the user's choices (the log level, nothing else) and
then, in Rust, before anything is written:

1. if the choice holds player data and a way out: a system dialog with the louder line and the
   buttons "Allow" and "Cancel";
2. if the level is `raw`: a second system dialog with the `raw` words of 22.4.1 and the buttons
   "Allow the complete log" and "Cancel".

`install` has no argument that says "confirmed". The window shows the same words in its review,
but nothing its script sends can stand for a yes. Cancel in either dialog installs nothing.

**Stored.** `installed.toml`, **format 2** (**(12-30)** now 3, with one more origin: 22.15.3). Per plugin: `version`, `sha256`, `capabilities`
(the grants given, as strings: `log:redacted`, `net:api.example.org`,
`net:hooks.example.com/in/abc/`, `storage:65536`, and today's `shared:frame` and so on), and
new: `off` (grants given and switched off), `origin` (`index` or `file`), `listed` (false for
a file whose version the official list did not have, 22.6), `installed_at` (UTC date and time;
**(12-29, S10)** not only a date: 22.6 compares it with the time of a read), `signer`
(the key id that verified the package, 16 hex digits). **(12-29, second)** Also `data_limit`
(bytes: the user's limit for the database of 22.9; only with the grant `data`), and the grant
strings `data:<bytes asked>`, `values:<count>`, `content:looks+panels+mfds` and
`memory:<bytes>`. `[seen]` holds per id the highest
version seen **and its SHA-256**. A level lower than asked is stored as given: a manifest that
asks `log = "raw"` and got `events` has `log:events`.

- Format 1 is not read: no shipped build has written the file (both features are off), so a
  reader for it would be code for nothing. The parser stays strict: an unknown key is `Corrupt`.
- **A file that does not read stops every sandboxed plugin** ("The list of installed plugins
  does not read") and is never overwritten by itself, so the floor is not lost silently. The
  page offers "Remove all sandboxed plugins"; that writes a new file whose floor comes from the
  signed minimum the PC has seen and `MIN_AT_BUILD`. What only the old file knew is lost then,
  and the dialog says so.
- **A file that cannot be opened** (another user's, or held by another program) may be a good one
  (12-29, after review). The plugins are stopped all the same, with the state
  `installed_list_not_opened`, but "Remove all" is not offered (`list_unreadable` is false) and is
  refused: "The list of installed plugins cannot be opened. Nothing was removed." The file is
  judged again under the lock, after the question and after the plugins have stopped, right before
  a new list takes its place.
- `MAX_CAPABILITY_CHARS` is 64 today and a host name may have 253 characters: a grant string
  that long would write a file the next start cannot read. It becomes 400 (`net_ws:`, 253 and a
  prefix of 128), and a drift test builds the longest grant string and the largest grant list a
  manifest can ask and reads the written file back.

**Checked on every use.** The runner holds the set that is given and on, fixed for the life of
an instance. It gates every action by its type and every event by its source; each service
checks the value again (the host and prefix, the level, the size). A change of the set ends the
instance, drops its queues and starts a fresh one.

**An update: compared with what was given, never raising the log.** The update review
(section 13) compares the new manifest with the **stored grants** (given, on or off), not with
the old manifest.

- A grant that stays keeps its state, off included. A grant the new version no longer asks is
  dropped.
- **`log` never goes up in an update.** The level after an update is the lower of the level
  given before and the level asked now. A user who chose `events` under a manifest that asks
  `raw` is not asked again at every update; the page keeps offering the higher level (below).
  A plugin that had no `log` and now asks for it: the user picks a level as at install.
- More is: a new key; a new host, or a shorter prefix on a host; a larger storage; a new
  relay-profile value; **(12-29, second)** a new content kind, more values, more memory. A
  larger `data` is **not** more: the limit is the user's (22.9.2). Content items that are new,
  changed or gone are named in every update review, with the buttons of new and changed panels
  (22.10). Each is a new line with its words; approving the update gives them,
  cancelling keeps the old version.
- **Consent is to the code** (section 13, "What ends sharing"). So whenever the grants that are
  on after the update hold player data and a way out, the backend shows the louder dialog
  again, also when nothing is more, with the first sentence "This is new plugin code
  (version <v>)." With `raw` on, the `raw` dialog as well. Cancel keeps the old version.
- By construction `install` cannot store a level above min(asked, picked) and cannot store
  `raw` or the pair of 22.4.5 without the dialog of this call: test
  `raw_and_louder_need_the_backend_dialog`, by every command order.

**Switched later without uninstalling.** Built in 2.3: the whole plugin off (as for any
plugin), and the `log` level on the plugin's page: off, down, or up to what the installed
package asks. Down and off take effect at once. Up goes through the backend dialogs above
(louder when a way out is on, `raw` for `raw`). Every change restarts the instance;
`start.grants` tells the plugin what it has. `off` in `installed.toml` and the gate are general,
so a switch for `net` or `storage` is one command more; whether to add them is question 5 of
22.8. The relay-profile keys have their own controls on the relay's page (groups, Start
sharing, See my team).

### 22.6 Install from a file

**What the user picks.** In Settings, Plugins: **Install from a file...** opens the system's
file dialog for one `.zip`. The path comes from that dialog only: no drop on the window, no
link, no command with a path from the window's script, no plugin can ask for it.

**What the file is.** A **bundle**: a zip with exactly two entries (**(12-31)** or a third,
`<id>-<version>.pub`, its maker's public key: 22.15; the file ends in `.zip` or `.starorg`),
`<id>-<version>.scplugin` and `<id>-<version>.scplugin.sig`, the two files a release already
has (section 12). The packer of each plugin's repository makes it as a third release asset.

**How it is read**, on a worker thread with a limit of 10 s, never on the window's thread:

- the path must be a plain file (not a folder, pipe, device or link to one) of at most the
  package cap plus the signature cap plus 64 KiB; it is read once through a reader that stops
  one byte above that, so a file that grows while it is read is refused;
- the package reader's own archive rules: the last end record, no zip64, no multi-disk, no name
  twice, no link, no path; exactly 2 entries; stored or deflated and nothing else; an encrypted
  entry is refused;
- which entry is which is told by the suffix (`.scplugin`, `.scplugin.sig`); the names are
  trusted for nothing else: id and version come from the signature and the manifest;
- each entry is inflated through a reader that stops one byte above its cap (`MAX_PACKED` for
  the package, `MAX_SIGNATURE` for the signature), whatever size the zip states. A small zip
  that would inflate to gigabytes is refused after at most 8 MiB.

**The same checks, by the same code.** The bundle reader hands the two byte strings to the
package reader. There is **no other path into the sandbox**: the review and the install are one
pair of functions with the origin as an argument. The reader's result says who signed
(`Signer`, today one value: a StarOrg key with its key id), so that another kind of signer can
be added later without touching the callers.

**A plugin key alone must not be enough.** From the index a package needs three things: the
index entry with its hash, the signed statement, and the signature. A file that needed only the
signature would turn the theft of one plugin key (a release secret of one repository) into code
on every PC whose user opens a zip from a chat, at any higher version, shown as "signed by
StarOrg"; and dropping that key in the next app version does nothing for PCs on the older one.
It would also let an old, still listed version with a known hole be handed to a fresh PC. So a
file is held to the official list as well:

- At every review of a file the host first tries a fresh read of the index and the statement
  (5 s limit), due or not. A failed read does not refuse the file.
- `index-state.json` keeps what the last good read with a valid statement listed: per id the
  versions with size, SHA-256 and `yanked` (new; its schema number goes up, and like
  `installed.toml` no shipped build has written the old one).

| The version of the file | Result |
|---|---|
| Listed, by the read just made or by the stored listing | Size and SHA-256 must equal the entry. `yanked`: refused. Lower than the newest listed version that is not yanked and that this app can run: refused, "Older than the published version <v>". Otherwise it installs and runs like one from the index |
| Not listed, and the read just made succeeded | Developer tools off: refused, "This version is not published." Developer tools on: installs and runs, marked **Not published** for good (row, page, review) |
| Not listed, no read now (offline) | Developer tools off: installed and **held**: it does not start, "Waiting for the official list: connect to the internet once." It starts by itself when a read lists this version with the same SHA-256 and the row above lets it (12-29, review), and is stopped with "This copy is not the published one" when a read lists it with another, or lists the id without it. Developer tools on: as the row above |

Developer tools is the existing plugin `tools.starorg.devtools`; turning it on is the user's own
act in the app and cannot be done by a file. That is the owner's way to hand out a build before
its release. Whether an unpublished file should instead run for everybody is question 3.

The other checks, the same for both origins: the signature by a key **of this id's row**, not
legacy; signed version equals manifest version; the id has a slot (else "This version of
StarOrg Codex does not know this plugin. Update the app."); not below the minimum (the floor of
`installed.toml`, the signed minimum seen, `MIN_AT_BUILD`); within the id's ceiling; package
limits and `min_app`; the stop list for this id and version with every block the PC has
(`BLOCKED_AT_BUILD` included; a block may name a version the index never listed); the review
and the grants of 22.5. An install from the index still needs a valid statement; a file needs
one only through the listing above.

**What the review of a file says first**, above the name and the grants, one of: "Published
version"; "**Not published.** This file is not in StarOrg's official list. Only install it if
you got it from StarOrg yourself."; "Not checked yet: no connection to the official list. It
will not start before that." The signer comes after, as a detail ("Signature: StarOrg key
<id>"): a valid signature says who made the file, not that it is current or wanted.

**The file is read once.** `review` reads and checks the bytes and keeps them in memory under a
one-time ticket (one at a time, 5 minutes). `install` takes the ticket and the user's choices
and writes those bytes. The path is not opened again, so a file swapped after the review
installs nothing.

**A second copy, a lower version, another id**

| Picked | Result |
|---|---|
| The installed id, version and SHA-256 | "Already installed." Nothing changes |
| The installed id and version, other bytes | Refused: "Another file with this version is installed." One version is one file: the floor in `installed.toml` keeps the SHA-256 of the highest version seen, also after removal. One exception, next paragraph |
| The installed id, a higher version | An update: the update review of 22.5 and section 13; it ends sharing or other consent as an approved update does |
| The installed id, a lower version, or one below the floor after a removal | Refused, as from the index |
| Another id that has a slot | Its own install; ids never replace each other |
| An id with no slot | Refused |
| A file that is not a bundle, or a `.scplugin` alone | Refused with a fixed text that names what is expected |

**The published file replaces an unpublished one of the same version.** A handed-out build and
the release built later by CI can carry one version number and other bytes. When the stored
copy has `listed = false` and a read with a valid statement lists that version with another
SHA-256, the plugin is stopped ("This copy is not the published one"), and installing the
listed file, from the index or from a file, is allowed: the floor's hash for that version
becomes the listed one, and the review says "Replaces the unpublished copy." A copy that was
installed as listed is never replaced this way: for it, another hash under the same version
stays refused, and a listing that changes its hash stops it until a higher version.
Test: `listed_hash_replaces_unlisted_file_hash`.

**Where it came from, and updates.** The row and the page say "Installed from a file on
<date>", the version, the first 12 characters of the SHA-256, and "Not published" where that
holds. When the index lists the id, updates are offered from the index as for any plugin, and
installing one makes the origin `index`. When the index does not list the id at all, the page
says "No updates are offered for this plugin."

**Offline, and "list too old".** The signature, the row's keys, the ceiling, the floor,
`MIN_AT_BUILD`, `BLOCKED_AT_BUILD`, the stored listing and every block the PC has seen need no
network. A published version whose entry is in the stored listing installs and runs on a PC
with no internet; anything else is held as above. What runs then still follows 22.3: with a
grant that is a way out and no stop list read in the last 7 days, the plugin waits ("Waiting
for the stop list: connect to the internet once") and starts by itself after the next good
read. A file does not get around either rule.

**Store build.** Follows `SANDBOX_IN_STORE`, with its own constant `FILE_INSTALL_IN_STORE` so
that it can be turned off alone after a certification answer.

**A zip that is unsigned, or signed by someone else: not decided, not in the briefs.** The
safest way to allow it, if the owner wants it:

- only while the Developer tools plugin is on, behind a switch there with its own confirm, and
  **never in the Store build** (compiled out, not a setting);
- shown as "Unverified: not checked by StarOrg" on the row, the page and the review, for good,
  in a group of its own; never an id under `tools.starorg.`;
- a compiled-in ceiling lower than any first-party one: `log` at most `events` together with
  `net`, or at most `redacted` with no way out at all; **never `raw`**; no `user_origin`,
  `sign_in`, `secrets`, `shared`, `team`, `hid`; small storage; no identity signal;
- pinned: by its key at the first install when it is signed (later versions must be by the same
  key), by its hash when it is not (every change is a new review); no updates from anywhere;
- it needs the general loader (ids the app does not know), which is the larger part of the work.

Recommended: not in 2.3, and decided together with third-party publishing.

**Decided in S10 (12-29), where the text left room or the build contradicts it.** Code:
`crates/starorg-plugin-host/src/` (`bundle.rs`, `content.rs`, `package.rs`, `installed.rs`,
`review.rs`, `installer.rs`, `saved.rs`), `app/src-tauri/src/plugins/sandbox/install.rs`,
`app/src-tauri/src/contract/plugin_packages.rs`.

- **Whose key.** The signature is checked before the manifest is read, so the slot is the one
  whose key verifies. A package of an unknown plugin signed by an unknown key therefore reads
  "not signed by a key this version knows"; "does not know this plugin" is only for an id
  without a slot that a known key signed. The id of an unverified file is never read or shown.
- **`installed.toml`.** `[seen]` also keeps whether that version was listed, so the published
  file can replace an unpublished one after a removal as well. "Held" is not stored: it is worked
  out at every look from `listed`, the stored listing and the Developer tools switch. Turning
  Developer tools off therefore holds or stops an unpublished copy again. A log level the user
  declined is stored as `log:events` in `off`, so an update still knows it was asked.
- **A copy listed when it was installed** keeps running when its version leaves the list without
  another hash: stopping a version is what a block is for.
- **The ticket** is used up by every answer, a Cancel in a dialog included. After the dialogs
  everything is reviewed again (a block or a listing may have come meanwhile), and only then the
  plugin is stopped and its files change. While that lasts its state is `changing`.
- **A damaged `index-state.json`** is never written over by a read: every plugin waits and no
  review works until the user has it repaired with `plugins_repair_stop_list` (12-29, section 14,
  "Repair of a damaged file").
- **Package limits.** `MAX_UNPACKED` (8 MiB) is above the sum of the caps of the single files, so
  it is a backstop that no package reaches.
- **The buttons of a panel** (22.10) are not read by the host. The review carries the JSON text of
  every new or changed panel and MFD, and the window lists each button with its real action through
  the designer's own importer; a second parser in Rust could disagree with it.
- **What the window can call.** The 12 commands (13 with `plugins_repair_stop_list`) exist in every build, like the relay's, and answer
  "not available in this version of the app" without the feature or without a slot. They are not
  "under `sandbox`" as first written: the command list, its TypeScript copy and the drift test
  are one for all builds. `PluginInfo.package` and `PluginList.packages` are left out there. No
  display and no overlay window may call one.
- **Dialogs** come from the system through Rust with the buttons of 22.5. Without a dialog
  service, and when it is closed, the answer is no.
- **When the official list is read.** By itself every 6 h while something is installed, 30 min
  after a failure; when the user turns a sandboxed plugin on and the last answer is older than
  1 h, before it starts (at most 5 s). At the start of the app the same read runs **beside** the
  plugins that start, not before them: a new block stops them a few seconds later.
- **Memory of an instance** is what the manifest asks, or 16 MiB, and never more than its row. A
  package of content only starts no thread: it is checked and counts as running.
- **`SANDBOX_IN_STORE` and `FILE_INSTALL_IN_STORE`** are in `plugins/sandbox/mod.rs`, both on
  (owner's answer of 12-25, and the recommendation of question 4 for the second). They decide
  nothing before a Store build has the feature.
- **Uninstall** turns the plugin's switch off. Its secrets go in the same step once S9c gives
  plugins secrets; there are none yet. `update_block_and_uninstall_end_sharing` runs against the
  hook: no adapter exists before S9c.
- **Built here ahead of its task:** the manifest keys `data`, `values`, `content` and `memory`
  and their grant strings (S9e, S9f, S9g; `memory` had no owner), the member rules of `content/`
  (S9f), and size, state and deletion of the database file without a SQL library (S9e). A plugin
  whose package needs `data`, `values` or `content` installs; the services behind them are still
  those tasks'. The 4 MiB a database adds to a row's charge (22.12) are S9e's (built 12-29, 22.9.8).

**Changed after the review of S10 (12-29).**

- **A held copy is reviewed by the read that lists it.** The same SHA-256 alone does not release
  it: the first row of the table above and the signed minimum hold for it too, as they would for
  the same file picked with the list at hand. A copy with `listed = false` is stopped, with
  Developer tools as well, while its version is `yanked` (state `withdrawn`), lower than the newest
  listed one this app can run (`older_than_published`), made for a newer app by the list's word
  (`needs_newer_app`), or below the minimum, listed or not (`below_minimum`). It becomes
  `listed = true` at the first read where none of that stands. An owner's hand-out build therefore
  stops when its version and a newer one are listed at once; the page offers the update. A copy
  that was listed when installed goes on through all four.
- **`min_app` is read from the package too**, for every origin and with Developer tools: the
  manifest is signed, the list's entry is not. It is checked again at every start, for an app that
  was set back to an older version ("it needs a newer version of StarOrg Codex").
- **The signer is checked at every look**, not only at install: when no key of the id's row has the
  stored `signer`, the plugin does not start (state `key_not_known`), whatever the list says and
  with Developer tools too. So an app release that drops a key also stops what that key signed. A
  planned change of key needs a release signed with the new key first: the way on for a stopped
  copy is a higher version, or uninstalling (keep the data) and installing the same file with its
  new signature.
- **The first `data_limit` is never below what is there.** It is the larger of min(asked, 50 MiB)
  and the size of a database an earlier install left, and the review names that number. The user's
  earlier limit itself is not kept after an uninstall. A database that an update no longer asks
  for stays on the page with its size and "Delete data" (`limit` and `asked` are 0).
- **For the page:** `yanked` (the warning of section 14) and `saved_bytes` (database and key-value
  file: the size in the uninstall's question).
- **A damaged `index-state.json`** no longer locks what needs no stop list: the page, the log
  level, the data limit, kept data and its deletion. Reviews and starts still wait.

### 22.7 Tasks (replaces the rows S9 and S10 of section 17)

Features in `app/src-tauri/Cargo.toml`, both off: `sandbox` (the runner, the services, install)
and `relay-plugin`, which needs `sandbox` and still excludes `relay`. CI builds and tests
`sandbox` alone as well.

Where code lives: `crates/starorg-plugin-host/src/sandbox/` is pure (no engine, no async
runtime, no network, no file): the traits, the gate, the queues, the budgets, a scripted guest.
Every service that touches a file, a socket or the log reader is in
`app/src-tauri/src/plugins/sandbox/services/`, over plain types of `starorg-plugin-net` and
`starorg-telemetry`, because `starorg-plugin-host` has neither as a dependency and
`starorg-plugin-net` must not depend on `starorg-plugin-api`.

| Id | Size | Phase | Depends on | What | Files | How it is checked |
|---|---|---|---|---|---|---|
| S9a | L | B | S2 to S8 | The generic runner and the service interface: the slot table with `keys`, `memory`, `sent_per_day` and its table tests (no row needs relay code; a test row), one runner per id, the grant gate, event queue and budgets per plugin, the total run time window that holds delivery and fails nobody, failure isolation, readiness from the package state, the always-services (timers, status). `start` gets `grants`; `mode`, `settings`, `secrets` become optional. Behind `sandbox`. No relay code | `crates/starorg-plugin-host/src/sandbox/` (pure: runner, gate, queue, totals, the `Service` and `Guest` traits, a scripted guest for tests), `crates/starorg-plugin-api/src/wasm/` (`start`), `app/src-tauri/src/plugins/sandbox/` (threads, the engine behind `Guest`, the table), `app/src-tauri/Cargo.toml` | `two_plugins_share_nothing`; `a_trap_fails_one_plugin`; `a_host_panic_fails_one_plugin`; `total_budget_holds_delivery_and_fails_nobody`; `earlier_row_goes_first`; `slot_table_fits_the_totals`; `no_key_in_two_rows`; `action_without_its_grant_is_dropped_and_counted`; `event_without_its_grant_is_never_sent`; `a_grant_change_restarts_the_instance_and_drops_its_queues`; `a_full_queue_drops_and_counts`; the engine rows of section 16 through the runner; the relay fixtures round-trip unchanged. **(12-29, second)** Also: the row fields `memory` (16 MiB when not said) and `wasm`, and `slot_table_fits_the_totals` on the charge of 22.12; `Granted` reads `data:`, `values:`, `content:` and `memory:` (the manifest's `memory` sets the instance's cap); the gate takes an action's grant from `starorg-plugin-api`, so that S9e and S9g add no line to the runner; the four runner rules of 22.12 (`module_is_dropped_with_the_sandbox`, `stop_flag_is_checked_before_each_action`, `so_free_is_never_called_for_nothing`, `no_room_is_a_refusal`) |
| S9b | L | B | S9a, S7 | The services of 22.4 that are built now: the log tap and the three levels with `redact`, the two line types and the live rule; `net_request` on a `check_target` that takes a plain target, strict for named hosts, with path prefixes, `SHARED_HOSTS` and the persisted day count; storage with held writes. The manifest key `log` and the `host/prefix/` form of `net`, their ceiling rows and grant strings | `crates/starorg-telemetry/src/gamelog/` (`redact.rs`, the tap in `mod.rs`), `crates/starorg-plugin-net/src/` (`target.rs`, a `named.rs`), `crates/starorg-plugin-api/src/` (`manifest.rs`, `ceiling.rs`, `wasm/`), `crates/starorg-plugin-host/src/` (`grants.rs`, `status.rs`; the grant checks of each service, pure, in `sandbox/`), `app/src-tauri/src/plugins/sandbox/services/` (`log.rs`, `net.rs`, `storage.rs`, `usage.rs`) | 22.7.1 |
| S9c | L | B | S9a, S9b | The relay adapter: what the old S9 listed (feed gate to events, modes and restarts, team slot, status, Activity lines, the secrets of an address, the room id store, the Need help reasons, what ends sharing), as services and one adapter on the runner, behind `relay-plugin`. Without the session (S19) | `app/src-tauri/src/plugins/sandbox/relay/`, `telemetry.rs` (filtered feed) | the old S9's checks |
| S9d | M | later | S9b, and a row that needs it | Named-host WebSocket (`net_ws`, `Rule::NetWs`) and catalogue signals for sandboxed plugins, as specified in 22.4.2 and 22.4.4. Not started before a plugin of the owner's needs one of them | `crates/starorg-plugin-net/src/named.rs`, `crates/starorg-plugin-api/src/`, `app/src-tauri/src/plugins/sandbox/services/` | `named_host_table` for sockets; a 3xx handshake; frames in the day count; `signals_follow_the_selector` |
| S9e | L | B | S9a (its `Service` trait and grant names only) | **(12-29, second)** The data service of 22.9: `rusqlite` pinned exactly with `bundled`, `hooks`, `limits`; one file, connection and worker thread for each plugin; the three checks, the limits and switches, the time and write clocks, the free-space floor, pages of rows, `sql_batch`, `sql_migrate` and the schema rule, the damaged-file rule; the manifest keys `data` and `data_schema`, their ceiling row and grant string; `start.data`; the installer's growth and the Windows build time written into 22.9.1. Behind `sandbox` | `crates/starorg-plugin-api/src/` (`manifest.rs`, `ceiling.rs`, `wasm/`), `crates/starorg-plugin-host/src/sandbox/` (`data.rs`: the keyword rule, the authorizer's decision as a pure function over plain types, the classes, the clocks), `app/src-tauri/src/plugins/sandbox/services/data.rs` (the only file that names `rusqlite`), `app/src-tauri/Cargo.toml`, `Cargo.toml`, `deny.toml` if needed, `THIRD_PARTY_NOTICES.md`, `crates/starorg-cli/tests/no_http.rs`, `.github/workflows/ci.yml` (`cli-deps`) | 22.9.6; `cargo deny` |
| S9f | M | B | S10 (the installed packages), the packs module (built) | **(12-29, second)** Cockpit content of 22.10: the `content/` members and their limits in the package reader, `plugin.wasm` optional for a content-only package, the manifest key `content` with its ceiling row and grant string; `packs_documents` also lists the documents of plugins that are installed, switched on, not blocked and not held under the stub's name with host-made ids and `plugin = true`; the designer's groups read "Plugin: <name>"; the content preview for the install and update review by a ticket. Behind `sandbox`. **Built 2026-12-29** (22.10.1) | `crates/starorg-plugin-host/src/package.rs` (and a `content.rs`), `crates/starorg-plugin-api/src/` (`manifest.rs`, `ceiling.rs`), `app/src-tauri/src/packs/` (the hand-off), `app/src-tauri/src/contract/packs.rs`, `app/src/lib/contract/packs.ts`, `app/src/lib/designer/packItems.ts`, `app/src/lib/packs.ts` | 22.7.3 |
| S9g | M | B | S9a (its `Service` trait and grant names only) | **(12-29, second)** Live values of 22.11: the manifest key `values` and the `[values.*]` tables with their ceiling row and grant string; the action `value_set`; the host's map with the checks, the rate and the clearing at every instance end; `plugin_values` in the `telemetry_signals` answer of this PC's windows only, and the declarations command; in the designer: the reading, the picker's group, "from <plugin>" on the title line, the refusal in rules. Behind `sandbox`. **Built 2026-12-29** (22.11.1) | `crates/starorg-plugin-api/src/` (`manifest.rs`, `ceiling.rs`, `wasm/`), `crates/starorg-plugin-host/src/sandbox/values.rs` (pure checks), `app/src-tauri/src/plugins/sandbox/services/values.rs`, `app/src-tauri/src/contract/signals.rs`, `app/src/lib/contract/telemetry.ts`, `app/src/lib/designer/` (`values.ts`, `rules.ts`, `panel.ts`, a `pluginValues.ts`), `crates/starorg-signals/tests/` (the family test) | 22.7.3 |
| S10 | L | B | S9a | **(12-29, second: plus the rows of 22.7.2 marked so)** Install, update review, uninstall, block state, for any slot id, from the index and from a file: the bundle reader; the reader entry without an index row, the row's keys and `Signer`; `installed.toml` format 2; the stored listing in `index-state.json`; `review` and `install` with the ticket and the backend dialogs; published, not published and held; grant lines, the louder line, the `raw` confirm, the log level on the page; "not the published one" and the replace rule; commands, contract types, mock; the package state, version, hash and origin on `PluginInfo`. Behind `sandbox` | `crates/starorg-plugin-host/src/` (`bundle.rs`, `package.rs`, `installed.rs`, `review.rs`), `crates/starorg-core/src/source/plugin_index.rs` (the source per slot, the stored listing), `app/src-tauri/src/plugins/sandbox/` (commands, dialogs), `app/src-tauri/src/contract/plugins*.rs`, `app/src/lib/contract/` | 22.7.2 |
| S10r | M | B | S9c, S10 | The relay's part of the old S10: the 14 relay commands become slot commands; `relay_team` keeps its name; a join link with no plugin says which one it needs | as the old S10 | as the old S10 |

**(12-29, second)** S10 also gains: `data_limit` and the four grant strings in
`installed.toml`; the install and update lines for `data`, `values`, `content` and `memory`;
the commands to set the data limit, to delete a plugin's data and to list and delete kept
data; uninstall with the required answer keep or delete; data size and state, content counts
and memory on `PluginInfo`. S11 also gains: used space, the limit control and **Delete data**
on a plugin's page, "Data of removed plugins", the uninstall question, the content preview
with its button list in the review, and the damaged and newer-schema notices. S9e and S9g
depend on S9a only through the `Service` trait and the grant names; S9f needs no runner.

S19 now depends on S9c. S11 depends on S10 and S10r and gains the review with grant lines, the
louder line, the log level control and **Install from a file...**; the two confirms are the
backend's system dialogs, not the window's. S12, S13, S14, S18a and S18b read "S9c" where they
say S9 and "S10r" where they mean the relay commands. S14's constant is joined by
`FILE_INSTALL_IN_STORE`.

#### 22.7.1 Tests of S9b

All fixtures are made up; no test touches a network or a real `Game.log`. **(12-29, after
S9b)** One ignored test, `real_logs`, reads the newest logs of the folder in
`STARORG_REAL_LOGS` on the PC of whoever runs it; it prints and asserts counts only.

| Test | Proves |
|---|---|
| `redact_table` | one fixture for each row and each form of the table in 22.4.1, the bare `key value` form among them |
| `every_parsed_line_shape_is_cleaned` | for each line shape a parser of `gamelog/` or `logscan.rs` reads (login with `accountId`, the join line with address and port, `@session`, channel disconnect, legacy login answer, ...): address, port, session id, account id and path are gone, handle and `geid` stay. A count test fails when a parser gains a shape without a fixture |
| `nothing_planted_survives_redaction` | a made-up address (v4, v6, with port), token, account id, path (`C:\Users\x\`, `C:/Users/x`, `Z:\home\x\`, `/home/x/`, `D:\Games\Some Name\`, a path that ends the line) and the known user and computer name, in every form, are in no output |
| `header_and_unstamped_lines_are_held_back`, `long_line_is_not_sent_cleaned` | at `redacted` the header, a continuation line and a 5000-byte line are not sent and are counted |
| `redaction_keeps_names_and_shape`, `redact_is_idempotent`, `redact_never_panics`, `redact_is_linear` | handles stay; the marker replaces only the value; fuzzed bytes; worst-case 4096-byte lines inside a fixed step count |
| **(12-29, after S9b)** `the_account_id_goes_where_no_key_names_it`, `a_learned_account_id_goes_from_every_later_line`, `what_an_account_id_is_learned_from`, `a_later_line_is_cleaned_with_what_the_login_told`, `the_account_id_goes_although_the_login_was_earlier` | the `subscribe` form; the learned number in any place, not inside a longer one; what teaches it and what does not; a tap or a plugin that comes after the login; a new log forgets |
| **(12-29, after S9b)** `your_handle_stays_where_the_pc_has_the_same_name`, `the_name_of_the_pc_goes_beside_the_handle`, `a_quoted_login_does_not_free_the_name` | the handle stays in the game's own forms; the same name goes in paths, after a key of the PC and in another spelling; login words quoted in another line teach nothing |
| `events_level_has_no_text` | a `log_events` item has only kind, time and typed data; no handle, id or address from the fed lines is in it |
| `raw_needs_its_own_grant`, `raw_batch_never_crosses_a_level_change` | with `log:redacted` no raw line is ever sent (the types do not allow it); raw batches waiting when the level goes down are dropped before the next instance starts |
| `old_lines_never_reach_a_plugin` | for lines **and** events: a `Game.log` that exists at start; the same file gone and back; a change to a channel folder with last week's log; a poll between the old file leaving and the new one arriving. A new game start is live from its header at `raw`. A clock set back sends nothing |
| `log_batches_are_bounded` | 256 lines, 256 KiB, 8 waiting; the dropped count is right; at `raw` a 1 MiB line is cut and counted |
| `no_line_text_in_host_output` | a marker in fed lines is in no `Debug`, error, audit entry, Activity line or diagnostics text |
| `log_needs_game_log_reading` | with the reader off no event comes and the row says why; the mock and a replay feed nothing |
| `named_host_table` | both address families: public passes; loopback, private, link-local, mapped and translated IPv6, 6to4 and Teredo (around a public and around a private IPv4), unspecified, multicast are refused with no confirm |
| `only_granted_hosts`, `path_stays_under_the_prefix`, `redirect_is_refused`, `one_public_one_private_answer_is_refused` | a host not in the grant; a path outside the prefix and each refused path form; a redirect to a named and to another host; a name with both kinds of answer |
| `no_shared_host_without_a_prefix` | a stub with a host of `SHARED_HOSTS` and no prefix fails the table test; a package cannot ask a shorter prefix than its ceiling |
| `net_limits`, `sent_count_survives_a_restart` | rate, in flight, sizes; the day count holds request line, headers and body, is not reset by a restart, a failure or a reinstall, and a damaged usage file counts as used up |
| `storage_is_per_id_and_capped`, `storage_writes_are_held` | no other id's file; `full`; an unchanged value writes nothing; one file write in 5 s; the day cap; the file is written at stop |
| `longest_grant_string_reads_back` | the longest grant string and the largest grant list a manifest can ask are written to `installed.toml` and read back |
| `list_too_old_follows_the_grants_that_are_on` | a plugin with `net` stops after 7 days; one without a way out goes on |

#### 22.7.2 Tests of S10

| Test | Proves |
|---|---|
| `bundle_rows` | not a zip; one entry; three; names that differ; a nested zip that is not the package; too big; an entry that inflates past its cap (refused after the cap, not after the whole); an encrypted entry; another compression; a folder, a pipe and a growing file as the path; the hostile rows of the package table through the bundle |
| `file_and_index_use_one_review` | the same package gives the same review but for the first line and the origin |
| `key_of_one_slot_does_not_sign_another` | a package of row A's id signed by row B's key is refused, from the index and from a file |
| `file_listed_must_match`, `file_yanked_is_refused`, `file_older_than_published_is_refused` | the listed cases, by a fresh read and by the stored listing |
| `file_unlisted_needs_developer_tools` | read succeeded, not listed: refused; with Developer tools on: installs, runs, marked for good |
| `file_install_offline` | no network: a version in the stored listing installs and runs (with `net` it waits for the stop list); one that is not is held, starts after a read lists it with the same hash, and is stopped by a read that lists another hash or not at all |
| `a_held_copy_is_reviewed_by_the_read_that_lists_it` | (12-29, review) withdrawn, older, for a newer app, below the minimum: stopped with and without Developer tools, never marked as listed; released once nothing stands against it; a listed copy goes on when withdrawn and its page warns |
| `the_packages_own_min_app_counts`, `an_installed_package_is_held_to_this_app` | (12-29, review) the manifest's `min_app`, listed with a lower one, unlisted and offline; at a start, that and a key the row no longer has |
| `a_dropped_key_stops_what_it_signed` | (12-29, review) with a good list and Developer tools; it can be uninstalled |
| `data_left_here_is_counted_and_shown`, `a_damaged_stop_list_does_not_lock_the_rest` | (12-29, review) the first limit, a database without its grant, `saved_bytes`; the calls that read `installed.toml` alone |
| `file_blocked_is_refused` | by a stored block, by `BLOCKED_AT_BUILD`, and by a block of a version the index never listed |
| `second_copy`, `same_version_other_bytes`, `lower_version`, `other_id`, `unknown_id` | the table of 22.6, the floor's hash after a removal among them |
| `listed_hash_replaces_unlisted_file_hash` | an unpublished copy is stopped and replaced by the published file of the same version; a copy installed as listed is not |
| `file_swapped_after_review` | the bytes reviewed are the bytes installed; an old ticket installs nothing |
| `unsigned_or_other_key_is_refused` | no path installs it in any build |
| `grant_lines`, `louder_line_names_what_leaves` | one line a grant; the pair of 22.4.5 gives the boxed line with names and ids spelled out |
| `raw_and_louder_need_the_backend_dialog` | by every command order and with any arguments, nothing stores `raw` or the pair without the dialog of that call answering yes (the dialog is a trait with a scripted answer in tests) |
| `update_compares_with_what_was_given`, `declined_level_is_not_raised_by_update` | each kind of "more"; less asks nothing; off carries over; a manifest that still asks `raw` leaves `log:events` as it is and shows no `raw` dialog |
| `update_asks_again_for_player_data_with_a_way_out` | an update with the same grants shows the louder dialog with the new-code sentence, and the `raw` dialog when `raw` is on; cancel keeps the old version |
| `log_level_switch` | off and down at once; up only through the dialogs; the instance restarts; the service refuses the old level |
| `installed_toml_format_3`, `a_damaged_installed_list_stops_all_and_is_kept` | the new fields round-trip; formats 1 and 2 and an unknown key are `Corrupt`; the file is not overwritten |
| `uninstall_removes_one_id` | package, grants and secrets of that id; another plugin untouched; the day count stays. **(12-29, second)** Its saved data follows the answer: `uninstall_keeps_or_deletes_data_as_answered` (the command has no default; keep leaves the key-value file and the database and lists them; delete removes both; a reinstall finds kept data and applies the schema rule) |
| **(12-29, second)** `data_limit_is_the_users` | install gives min(asked, 50 MiB); an update that asks more leaves it; the command clamps to used..row ceiling..10 GiB; nothing else writes it |
| **(12-29, second)** `lines_for_data_values_content_memory` | each has its line in the words of 22.9.2, 22.10, 22.11, 22.12; memory only above 16 MiB |
| **(12-29, second)** `update_names_content_changes` | new, changed and gone items by name; a new kind, more values and more memory are "more"; a larger `data` is not |
| **(12-29, second)** `content_only_package` | installs with no `plugin.wasm` and never gets a runner; with any other capability and no `plugin.wasm` it is refused; a module over the row's `wasm` cap is refused |
| **(12-29, second)** `plugin_data_is_in_no_backup_or_report` | the settings backup holds none of `plugins/data/`; the diagnostics report holds id, size and state only |
| the old S10's `install_and_block_without_a_restart`, `samples_match_the_committed_file`, `update_block_and_uninstall_end_sharing` (through the adapter hook) | as before |

#### 22.7.3 Tests of S9f and S9g (12-29, second)

Every document, name and value is made up.

| Test | Proves |
|---|---|
| `content_members` (as built: `content_only_package` in `package_tests.rs`) | each kind reads; a 25th document, one over 256 KiB, 2 MiB together, a name outside the grammar, a Windows device name, a nested folder, an `overlays/` or `sounds/` folder, a kind without a file and a file without its kind each refuse the package |
| `content_goes_through_the_import_readers` | a panel with a dangerous button, an unknown element kind, an identity binding, markup in a label and a URL: listed as an import lists it, the button gone, with no "keep" |
| `content_ids_are_stable_and_never_taken` | the same id after an update and a reinstall; two plugins with one file name get two ids; an id of a built-in or a pack item is refused |
| `content_follows_the_plugin_state` | on: listed under "Plugin: <stub name>"; off, blocked, held, removed: not listed, and a design that uses an item shows "missing: <plugin>: <item>" unchanged on disk; the player's duplicate stays |
| `content_name_is_the_stubs` | no word of the package or index reaches the group label |
| `review_lists_every_button` | the install review and an update that changes a panel list each button as label and real action |
| `value_ids` | the namespace grammar; no catalogue family is `plugin` (Rust and the generated TS list); two rows cannot share a slug |
| `value_checks` | out of range, not finite, an unknown state key, text over its cap or with control characters, a wrong kind, an undeclared name: N/A or dropped, counted, nobody fails |
| `value_rate` | over 20 actions a second or 16 values: dropped and counted; latest wins |
| `values_clear_when_the_instance_ends` | stop, failure, block, off, update: every value reads N/A before the next instance starts |
| `plugin_values_are_on_no_bus_and_in_no_other_answer` | after a `value_set` the bus has no new id and no changed sample; the LAN answer, the overlay's, the bridge's, the MCP tools and the relay's filter input hold no `plugin.` key; a marker text is in none of them |
| `readings_for_plugin_values` | not installed, off, not set, wrong kind, and an answer without the block ("Not shown here") |
| `plugin_value_is_refused_in_rules` | a `when`, a stack case and a follow-page rule naming `plugin.x.y` are refused by `validateRule`; a tone on the part's own value is kept |
| `panel_says_which_plugin` | a panel with one plugin value has "from <stub name>" on its title line under every look |

### 22.8 Questions for the owner (recommended answer first)

1. **A new plugin needs an app release that names it** (its row, its ceiling and its keys are
   compiled in). Recommended. Otherwise the general loader with a ceiling signed by the plugin
   key, which is one key deciding everything.
2. **`redacted` keeps in-game ids (`geid`) beside the names.** Recommended as the owner's list
   reads. Otherwise they are removed too, and a plugin can no longer tell two players of one
   name apart or follow an entity through the log.
3. **A signed file whose version the official list does not have** runs only with Developer
   tools on, marked "Not published"; for everybody else it is refused, or held until the list
   has it. Recommended, because otherwise one stolen plugin key is enough to run code on any PC
   whose user opens a zip. Otherwise it installs for everybody with the mark; then the key
   alone decides.
4. **Install from a file in the Store build**: on, with its own constant. Otherwise off there
   until a certification answer.
5. **Switches for single grants.** Built: the whole plugin, and the log level (off, down, up).
   Add switches for internet and saved data too? Recommended: when a plugin exists that is
   useful without them.
6. **The numbers marked p**: 8 rows, 256 MiB, 4 s of run time in 10 s for all (delays, never
   stops), 30 requests a minute, 4 MiB sent a day unless the row says more, 256 lines a batch,
   storage ceiling 1 MiB. **(12-29, second)** And: a database of 50 MiB at install; writes
   refused under 4 GiB free; 250 ms a statement; writing 3 s in a minute and 10 minutes a day;
   500 rows a page; 24 content documents; 32 values, 20 `value_set` a second.
7. **Not decided, not opened: may third parties publish?** Everything here assumes they may
   not. It decides the general loader, author keys and the ceiling question (1).
8. **Not decided: a zip that is unsigned or signed by someone else.** Recommended: not in 2.3;
   if wanted, as in 22.6 (Developer tools only, marked unverified, lower ceiling, never `raw`,
   never player data together with a way out beyond `events`, never in the Store build).
9. **(12-29, second; replaces the question as first asked.) A database for each plugin.** The
   owner named a size the user can raise to 10 GiB and, as an idea, a SQL database. 22.9 makes
   that one SQLite file for each plugin and no free-form files. Recommended, with the cost
   said: about 9.8 MB of C source that reads SQL a plugin wrote, inside the app (22.9.1). Say
   no here and plugin data stays the 1 MiB key-value file until another store is designed.
10. **(12-29, second; the content half is answered by 22.10 and 22.11.) Which plugins come
    next, and what each needs**: log level, hosts and paths, saved data and its size, content
    kinds, values, memory. The ceilings of their rows cannot be written before that, and S9d
    waits for it.
11. **One key pair for each plugin repository** (22.2). Recommended. It means a new key pair,
    with an offline spare, for every plugin repository.
12. **When to merge `local/2.3` into this branch**: after S2 is committed and before the relay
    tasks (S9c, S10r, S18a) start, or `main` only until the Need help changes are on `main`.
13. **(12-29, second) Uninstall asks "keep or delete its data", with no preset.** Recommended.
    Otherwise a preset: keep (data piles up unseen) or delete (a reinstall loses months).
14. **(12-29, second) Where a plugin's own values are shown.** This PC's main and display
    windows only, in the first build. Recommended, because a text value can carry a player's
    name and a stream or a phone is a way out. Otherwise a switch on the plugin's page, off by
    default, for paired LAN devices and the stream overlay, which then counts as a way out for
    the louder line of 22.5. The bridge, the MCP server and the relay: recommended never.
15. **(12-29, second) Memory**: 16 MiB a plugin unless it asks, 64 MiB at most, 256 MiB for all
    rows counted with the host's buffer and the translated code (22.12). Proposed by the
    assistant, not yet confirmed. What the relay needs is not measured.
16. **(12-29, second) Full-text search and other virtual tables in a plugin's database**: off.
    Recommended until a plugin needs one; half of the SQLite CVEs of 2026 were there.
17. **(12-29, second) The app's own history in SQLite**: not in this work. Wanted as a later
    task (import of the JSON files, a way back, SQLite kept out of the CLI), or left as it is?
18. **(12-29, second) A file a plugin hands to the user** (an export): not offered. If a plugin
    needs it, it is a host "Save as" dialog, later.

### 22.9 Plugin data: one SQLite file for each plugin (second amendment, 2026-12-29)

Owner, 2026-12-29: plugin data "maybe configurable default small up to 10gb max or something",
and "for our data storage maybe we have a sql db and plugins can use it too" (said as an idea).
This section answers question 9 of 22.8 as it stood and replaces the last paragraph of 22.4.3.
Built 12-29 (S9e; what the build changed is marked in place and listed in 22.9.8). Numbers marked
p are proposals of this spec, not the owner's; the 10 GiB top is the owner's.

**Decided here**

- A plugin's larger data is **one SQLite file for each plugin id**, opened by the host only.
  The plugin sends SQL text with bound values as an action; rows come back as an event. It
  never gets a path, a file handle or a host function.
- **No free-form files.** A table with a BLOB column holds anything a file would, in pieces of
  at most 1 MiB, and there is then no name, no folder, no link and no "read a range" to get
  wrong. If a plugin must hand the user a file (an export), that is a host "Save as" dialog,
  later work, not a folder the plugin writes.
- The small key-value store of 22.4.3 **stays** as it is, with its 1 MiB ceiling, for settings
  and small state. A plugin may hold both grants.
- **The app's own history stays as it is in this task** (capped JSON). Moving it to SQLite is a
  separate later task with an import and a way back (22.9.7). A plugin never opens the app's
  file or another plugin's: data of the app reaches a plugin through grants (`log`, `signals`,
  `shared`), never through SQL.

#### 22.9.1 The library (checked and built 2026-12-29)

| What | Found | How it was checked |
|---|---|---|
| Wrapper | `rusqlite` 0.44.0, released 2026-12-10, MIT, declares Rust 1.89 (the workspace is on 1.94). Six releases since August 2026 | crates.io listing |
| What it links | `libsqlite3-sys` 0.41.0, MIT; with the feature `bundled` it compiles its own SQLite **3.55.0** (the newest release) from one C file with `cc` (already in `Cargo.lock`). SQLite itself is public domain | the crate archives (`Cargo.toml`, `build.rs`, `sqlite3.h`), sqlite.org |
| Features to turn on | `default-features = false`, then `bundled`, `hooks` (the authorizer and the progress handler; it pulls the feature `wal`, which is only API), `limits`. Not `load_extension`, `functions`, `vtab`, `backup`, `serialize`, `blob`, `trace`, `cache` | the archive's feature table |
| New crate names in `Cargo.lock` | four: `rusqlite`, `libsqlite3-sys`, `fallible-iterator`, `fallible-streaming-iterator` (`bitflags`, `smallvec`, `cc`, `pkg-config`, `vcpkg` were there) | `Cargo.lock` before and after, `cargo tree` |
| Advisories | `rusqlite`: RUSTSEC-2020-0014 (fixed in 0.23) and RUSTSEC-2021-0128 (2021; hooks, functions, collation). `libsqlite3-sys`: RUSTSEC-2022-0090 (fixed in 0.25.1) and RUSTSEC-2026-0459 (a crafted `-wal` file, fixed in 0.39.0). None is open for the versions above. sqlite.org lists ten CVEs fixed in 3.54.0 (October 2026): stack exhaustion through chained CTEs and `COLLATE`, heap errors in FTS3 and FTS5, the `-wal` read. All are in what a caller can reach with SQL or a crafted file, which is exactly this service | RustSec advisory-db listing, sqlite.org/cves.html |
| Authorizer | `Connection::authorizer`: a closure called while a statement is compiled, with a typed `AuthAction` (`Attach`, `Detach`, `Pragma`, `Function { function_name }`, `CreateVtable`, `DropVtable`, `Read { table_name, column_name }`, `Transaction`, `Savepoint`, `CreateTemp*`, `CreateTrigger`, `Recursive`, ..., `Unknown`) and the answer `Allow`, `Ignore` or `Deny` | `src/hooks/mod.rs` |
| Budget and stop | `Connection::progress_handler(n, closure)`: called every `n` steps of the statement's program, `true` stops it. `Connection::get_interrupt_handle()` stops it from another thread | `src/hooks/mod.rs`, `src/lib.rs` |
| Limits | `Connection::set_limit`: length of a value, of the SQL text, columns, expression depth, compound selects, program size, function arguments, **attached databases**, pattern length, variables, trigger depth, worker threads, and the newer parser depth, schema size, trigger steps and CTE count | `src/limits.rs` |
| Switches | `Connection::set_db_config`: `DEFENSIVE`, `TRUSTED_SCHEMA`, `ENABLE_LOAD_EXTENSION`, `ENABLE_FTS3_TOKENIZER`, `ENABLE_TRIGGER`, `ENABLE_VIEW`, `DQS_DML`, `DQS_DDL`, `ENABLE_ATTACH_CREATE`, `ENABLE_ATTACH_WRITE` | `src/config.rs`. **Not true for `ENABLE_LOAD_EXTENSION`** (12-29, S9e): 0.44.0 has no such switch, only the raw call. It is off unless turned on, `load_extension()` answers "not authorized" with nothing set, and the function is refused by name |
| Open flags | `SQLITE_OPEN_NOFOLLOW`, `SQLITE_OPEN_EXRESCODE` beside read-write and create | `src/lib.rs` |
| What the wrapper does **not** expose | pages written (`sqlite3_db_status`) and a heap limit for one connection. Both would need a raw call, and the workspace forbids `unsafe`. So writing is limited by time and by statement count, not by bytes (22.9.4), and memory by the cache size and the value length | grep of the archive |
| How the bundled copy is compiled | with `SQLITE_ENABLE_LOAD_EXTENSION=1`, `SQLITE_USE_URI`, FTS3, FTS5, R-tree, JSON, `dbstat`. So the dangerous parts are **in the binary** and are closed at run time by the rules below, not by leaving them out | `build.rs` lines 200-217 |

**What it costs.** About 9.8 MB of C source that parses text a plugin wrote: the first C code
in the app that takes plugin input, and nothing the `unsafe` rule of the workspace covers. The
WebAssembly engine was chosen partly to avoid exactly this. What stands against it: only
packages signed by a compiled-in key reach it; the authorizer, the limits and the switches
below cut the reachable surface to plain tables and indexes; the crate is in `cargo deny`'s
advisory check, which blocks a release; and the stop list can stop a plugin without a release.
**Measured (12-29, S9e)** with a small program that opens, prepares and steps, built with the
release settings, with and without the crate: **2.2 MB** more on Linux and **2.0 MB** more for
Windows (`x86_64-pc-windows-gnu`, cross-built); compressed with xz, about what an installer does,
**1.0 MB** and **0.9 MB**. A first build takes about 40 s more with 4 jobs at idle priority, nearly
all of it the one C file, once per target. **Not measured:** the app's own installer, and the build
time with MSVC on a Windows PC; the first CI run with the feature shows the build time. The Windows
app with `sandbox` is checked as in 22.14. **Windows:** the `bundled` build
needs only the C compiler the app's build already uses. **The musl CLI:** `starorg-cli` and `starorg-mcp` must never link
it; the two names go on `no_http.rs`' `FORBIDDEN` list and the CI `cli-deps` rule, as for every
sandbox crate.

#### 22.9.2 Manifest, grant, sizes

```toml
[capabilities]
data        = "200MiB"   # new: the size this plugin would like; at most the row's ceiling
data_schema = 3          # new: the highest schema number this package knows; 1 when absent
```

- Grant string `data:<bytes asked>`. First-party only, like every key of 22.4. A row's ceiling
  for `data` is at most 10 GiB.
- **The limit in force is the user's, never the manifest's.** At install it is the smaller of
  what the manifest asks and **50 MiB (p)**, and never less than a database that an earlier
  install left (12-29, S10). The review says so: "Saved data: this plugin keeps
  a database on this PC. It would like up to 200 MiB and starts with 50 MiB. Only you can raise
  that, on the plugin's page." On the page: used, the limit, a control from what is used now up
  to the row's ceiling (at most 10 GiB), and **Delete data**. The limit is stored as
  `data_limit` beside the grants (22.5); an update that asks for more changes the sentence and
  not the limit, so it is not "more" in the update review.
- Where: `<data>/plugins/data/<id>/data.db`, beside it `data.db-journal` while a write runs,
  `usage.json` (the write clock, 22.9.4) and at most one `damaged.db`. The names are the
  host's; the id is the checked plugin id. Not encrypted (the install line of a plugin with
  `secrets` says where secrets go: the keyring). **Not in the settings backup, not in the
  diagnostics report** beyond id, size and state.
- `start` gains `data { state, schema, used, limit }` for a plugin with the grant: `state` is
  `ok`, `new` (nothing was ever written), `newer` or `damaged` (22.9.5). `data` is absent when the
  file cannot be opened now (12-29, S9e): every action then tries again and answers `io`.

#### 22.9.3 Actions and events (api `"1"`, a minor)

| Action | Fields | Host checks |
|---|---|---|
| `sql` | `id`, `sql` (one statement, at most 8 KiB (p)), `params?` (at most 64 (p)) | the rules of 22.9.4; a write is one transaction by itself |
| `sql_batch` | `id`, `statements` (2 to 16 (p), each `sql` and `params?`) | writes only; **one transaction, all or nothing** |
| `sql_migrate` | `id`, `from`, `to`, `statements` (1 to 24 (p)) | runs only when the file's schema number is `from`, `to` is `from + 1` or more and at most the manifest's `data_schema`; one transaction that also sets the schema number; the longer budget below. Only before the first `sql` or `sql_batch` of an instance |

| Event | Fields | Body |
|---|---|---|
| `sql_rows` | `id`, `columns` (names), `count`, `truncated` | the rows as a JSON array of arrays, at most 256 KiB (p) and 500 rows (p) |
| `sql_done` | `id`, `changes`, `last_id?` | none |
| `sql_failed` | `id`, `class`, `at?` (the statement's place in a batch) | none |

- A value is null, a whole number (as a JSON number when it is within ±2^53, else refused as
  `bad_value`), a finite real, text, or bytes as `{"b64": "..."}`. One value is at most 1 MiB;
  an action still has to fit section 7's answer cap (256 KiB), so larger bytes are written in
  pieces.
- **Pages.** A query returns its first rows up to the two caps and `truncated = true` when
  there were more. The plugin asks for the next page itself with `LIMIT` and a key. The host
  keeps no cursor: no statement stays open between two events, so nothing a plugin forgets can
  hold a lock or memory.
- `class` is a closed list: `denied` (the authorizer or the keyword rule), `syntax`,
  `constraint`, `full` (the limit), `disk_low` (the free-space floor), `too_big` (a cap of this
  table), `bad_value`, `timeout`, `rate_limited`, `busy` (more than 32 (p) actions or 1 MiB (p) of
  them waiting, no room for the answer, or another program holds the file; the action was then
  **not done**: a place for the largest answer is kept in the plugin's queue before anything runs,
  12-29, after review. A queue with no place at all drops this answer too, and counts it),
  `newer_schema`, `wrong_schema` (a `sql_migrate` whose `from` is not the file's), `damaged`,
  `io`. **No SQLite error text reaches the plugin or a log**: it can quote data.
- Nothing of a statement, a value or a row is in any `Debug`, audit entry, Activity line or
  diagnostics text: ids, classes and counts only.

#### 22.9.4 What the host does to every statement

One connection and one worker thread (and the small thread of "Time" below) for each plugin with the grant, apart from the runner's
thread and from the window: a slow statement holds back neither events nor the UI. The
connection is opened when the instance starts and **closed when it ends for any reason**
(failed, blocked, off, update, uninstall), which rolls back what was open.

**At open**, by the host, before any plugin statement:

1. The path is built by the host; the folder is checked to be the plugin's own real folder and
   the file a plain file; flags read-write, create, `NOFOLLOW`, `EXRESCODE`. The path is
   absolute and never begins with `file:` (the bundled build reads such a name as a URI). A
   `data.db-wal` or `-shm` that lies there is **removed first**, and a file whose header asks for a
   write-ahead log is `damaged` (12-29, S9e: SQLite reads a log beside a file of any mode). On
   Linux the app's data folder is resolved first, because `NOFOLLOW` refuses a link anywhere in
   the path and `/home` is one on some systems.
2. Switches: `DEFENSIVE` on; `TRUSTED_SCHEMA`, `ENABLE_FTS3_TOKENIZER`,
   `ENABLE_TRIGGER`, `ENABLE_VIEW` (12-29, after review), `ENABLE_ATTACH_CREATE`,
   `ENABLE_ATTACH_WRITE`, `DQS_DML`, `DQS_DDL` off.
3. Limits: attached databases **0**; value length 1 MiB; SQL length 8 KiB; 64 columns;
   expression depth 64; 8 compound selects; 64 variables; pattern length 256; trigger depth **16**
   (12-29, S9e: at 0 every `ON DELETE CASCADE` fails, which counts as a trigger; triggers stay
   impossible by the switch and the authorizer); worker threads 0; parser depth, CTE count, trigger steps and schema size at small fixed
   values (all p). **They may only grow** (12-29, after review): they hold for reading the stored
   tables too, and SQLite calls a table made under a larger number corrupt, so a smaller number in
   an app update would set good databases aside as `damaged`.
4. Host pragmas: `journal_mode = TRUNCATE`, `synchronous = FULL`, `foreign_keys = ON`,
   `cache_size` 2 MiB (p), `temp_store = FILE`, `auto_vacuum = INCREMENTAL` on a new file
   (at its first write: the pragma itself writes a page),
   `max_page_count` = the user's limit divided by the page size, `secure_delete = OFF`.
5. Then the authorizer and the progress handler are set and stay for the connection's life.
   The host's own statements (the pragmas above, reading and setting the schema number,
   `incremental_vacuum` after Delete-heavy work) run with a flag the authorizer reads; no
   plugin statement can set that flag.

**Why no write-ahead log.** There is one connection, so nothing gains from it. A rollback
journal holds each changed page once, so it is as large as the database at most, plus 8 bytes a
page and its headers (under 1 %, 12-29, S9e: "never larger" was not exact): the disk use of
a plugin is bounded by **twice its limit**, by construction. A write-ahead log can grow past
that inside one transaction, and it adds two sibling files of the kind RUSTSEC-2026-0459 was
about.

**Three checks on every plugin statement**, each alone enough for the things it names:

1. **The first keyword** (after white space and comments, as SQLite reads them) is one of
   `SELECT`, `WITH`, `VALUES`, `INSERT`, `REPLACE`, `UPDATE`, `DELETE`, `CREATE`, `DROP`,
   `ALTER`, `REINDEX`. So no `PRAGMA`, `ATTACH`, `DETACH`, `VACUUM`, `BEGIN`, `COMMIT`,
   `ROLLBACK`, `SAVEPOINT`, `RELEASE`, `ANALYZE`, `EXPLAIN`. Text after the first statement is
   refused (`Error::MultipleStatement`, and the host checks the tail itself).
2. **The authorizer** denies, by an allowlist (what is not named is denied, `Unknown`
   included): `Attach`, `Detach`, `Pragma`, `Transaction`, `Savepoint`, every `CreateTemp*`
   and `DropTemp*`, `CreateTrigger`, `DropTrigger`, `CreateVtable`, `DropVtable`, `Analyze`;
   `Function` unless the name is on the host's list (the scalar, aggregate, date and JSON
   functions; **not** `load_extension`, `fts3_tokenizer`, `sqlite_compileoption_*`, or any
   name not on the list; and, 12-29, S9e, **not** `instr`, `replace`, `trim`, `ltrim`, `rtrim`,
   `unhex`, `json_patch`, `jsonb_patch`: see "Time" below); `Read` of any table whose name starts with `sqlite_` (but
   `sqlite_schema` and `sqlite_master` may be read), `pragma_`, or is `dbstat`, `bytecode`,
   `tables_used`, `sqlite_dbpage`, `sqlite_stmt`; and any action that names a database other
   than `main`. Allowed: tables and indexes in `main` (**no views**, 12-29, after review: see "Time"
   below), select, insert, update, delete,
   alter, reindex, recursive queries, and the two table-valued functions `json_each` and
   `json_tree`. **No virtual table can be made**: full-text search and R-tree are where half
   of the CVEs of 22.9.1 were; a plugin that needs search asks for it, and it is then one named
   module with its own review. `jsonb_each` and `jsonb_tree`, which the module list does not name,
   and `dbstat`, which is compiled in and readable, are refused by name.
3. **The limits** above. With attached databases at 0, `ATTACH`, `VACUUM` and
   `VACUUM INTO 'file'` fail inside SQLite as well (they attach), whatever the first two
   checks did.

**Time and the disk** (all p):

| What | Limit | Over it |
|---|---|---|
| One `sql` | 250 ms | stopped by the progress handler (checked every **50** steps, with the stop flag; at 1000 a statement on 1 MiB values ran 372 ms, at 50 255 ms, and plain queries cost the same); `timeout`; a write is rolled back |
| One `sql_batch` | 1 s | the same, the whole batch rolled back |
| One `sql_migrate` | 5 s | the same; the schema number does not change |
| All SQL of one plugin | 2 s in any 10 s | `rate_limited`. **The plugin is not `Failed`**: this is host time, not guest time |
| Writing statements | 60 a minute; their run time 3 s in any 60 s and 600 s a UTC day | `rate_limited`. The day's clock is in `usage.json`, written at most every 10 s and at stop; a file that does not read counts as used up for today |
| Waiting actions | 32 | `busy` |
| Size | the user's limit (`max_page_count`) | `full`; the statement is rolled back |
| Free space | a write is refused while the volume of the data folder has less than **4 GiB free (p)**, read by `starorg_core::fsutil::free_space` (`sysinfo` on Windows, where alone it is a dependency; `statvfs` through `rustix` on Linux) at most every 10 s; what cannot be read counts as none | `disk_low` |
| Rows back | 500 rows, 256 KiB | cut; `truncated` |

Bytes written cannot be counted (22.9.1), so "grinding the disk" is held by the share of time a
plugin may spend writing: 5 % of a minute and 10 minutes a day. That bounds the wear whatever
the statement does, and it is what a player would feel during play.

**The time limits hold only between steps** (12-29, S9e). SQLite looks at its progress handler and
at an interrupt between two steps of a statement's program, never inside one. With values of
1 MiB one call of `instr` or `replace` took over 4 s and one of `json_patch` or `unhex(x, y)` over
15 s, and nothing could stop it; `trim(x, y)` is of the same kind. Those eight functions are
refused, and a plugin does such work in its own code. Of the others `LIKE` and `GLOB` took the
longest, 163 ms.

**Three ways past that, found by the review and closed** (12-29):

- `ALTER TABLE .. ADD COLUMN e AS (instr(a, b))` was accepted: SQLite does not ask the authorizer
  about a generated column that comes in this way, and one `INSERT` then ran for seconds. After
  each `ALTER` the host counts the generated columns of all tables, and one more is `denied` and
  rolled back, whatever it calls. In a `CREATE TABLE` SQLite does ask, and there they are allowed.
  (`ADD COLUMN .. CHECK` is `denied` too: SQLite reads a `pragma_` table for it.)
- Views that name the view below twice double at each level while the statement is compiled, before
  any limit is looked at: seconds, and 740 MB. So **no views**, by the authorizer and by
  `ENABLE_VIEW`. The same shape with generated columns, chained `WITH` parts and 60 joined tables
  was tried and ends at a limit within 5 ms. A plugin keeps such a query in its own code; if one needs
  views, they come back with a rule that a view reads tables only.
- `SELECT count(*)` of a whole table is one step. SQLite looks at an **interrupt** inside it, so a
  second small thread of each database interrupts what is past its time, once a millisecond until
  it ends. The host's own statements (`COMMIT`, `ROLLBACK`) are never cut.

**Residuals, said openly**

- Three things are one step each, and look at no interrupt either: `DROP TABLE` and a `DELETE` without `WHERE` of a large table,
  and the flush at the end of a transaction. They can pass their time, and a stop waits for them.
- A statement that may begin runs to its own limit, so all SQL can pass its 2 s by one budget.
- A whole number above 2^64 in a parameter is a real to the JSON reader and is stored as one.
- Deleting a plugin's saved data deletes `usage.json` too; the app keeps the day's count in
  memory until it is closed.
- A large `ORDER BY`, `GROUP BY` or `CREATE INDEX` makes SQLite write a temporary file in the
  system's temp folder, outside the plugin's folder and limit. It is bounded only by the
  statement's time, and it is deleted when the statement ends. SQLite gives no way to place or
  cap it for one connection.
- During a write the disk holds up to twice the limit (the journal), and 1 % of it.
- A bug in SQLite that plain tables, indexes and expressions can reach is in the host's
  process (22.9.1, "What it costs").

#### 22.9.5 Schema versions, a damaged file, uninstall

- **The schema number is the plugin's; the host keeps it** (the file's `user_version`, which a
  plugin cannot read or set by SQL). `start.data.schema` tells it. After an update the plugin
  sends one `sql_migrate` for each step; each is one transaction with the new number, so a
  migration that fails or is stopped leaves the file at the old number, whole.
- **A package older than its data refuses, and damages nothing.** When the file's number is
  above the manifest's `data_schema`, `start.data.state` is `newer` and every SQL action
  answers `newer_schema`. The page says: "This plugin's data was written by a newer version.
  Update the plugin, or delete its data." (Lower plugin versions are refused by the floor
  anyway; this covers data kept across an uninstall and a handed-over data folder.)
- **A damaged file.** When opening or any statement reports corruption or "not a database",
  the connection is closed, `data.db` is renamed to `damaged.db` (an older one is replaced),
  `state` becomes `damaged`, every SQL action answers `damaged`, and **nothing new is made by
  itself**. The page says so and offers "Start with an empty database" and "Delete data". The
  app, the other plugins and the plugin's other grants go on. A first page that does not read
  beside a journal is **not** yet damaged (12-29, after review): a crash in the very first write
  leaves that, and SQLite empties the file when it opens it. It counts as `new`, and as `damaged`
  only when SQLite cannot open it. A file that cannot be read because another program holds it
  is **not** damaged either (12-29, Windows review): SQL actions answer `io` or `busy` until it is
  free, and nothing is renamed. Any other file that cannot be opened (wrong owner or rights, a
  disk error) has the state `unreadable` on the page (12-29, after review): SQL actions answer
  `io`, nothing is renamed by itself, and the page offers the same two ways out as for a damaged
  one. "Start with an empty database" then renames the old file to `damaged.db`.
- **Uninstall asks: keep or delete.** This replaces "removed on uninstall" in the
  [host spec](v2-plugin-host.md) (R5), the [threat model](v2-threat-model.md) and the
  [repository structure](v2-plugin-repo-structure.md), and "unless the user unticks it" in
  22.2 and 22.4.3. The question has two buttons and no preset: "Uninstall and keep its data
  (<size>)", "Uninstall and delete its data". It covers the database and the key-value file.
  Kept data is listed on the Plugins page under "Data of removed plugins" with its size and
  **Delete**, and is used again when the plugin is installed again (the schema rule above
  holds). Why: data may now be large and the player's own record of months; deleting it as a
  side effect of a reinstall would be the app's fault.
- An update and switching the plugin off keep the data. A block keeps it and closes it.

#### 22.9.6 Tests of S9e

No test touches a network. Every file is in a temp folder; every row and name is made up.

| Test | Proves |
|---|---|
| `one_file_per_id`, `path_is_the_hosts` | two ids, two files; no action field can change the path; a link at the file's or the folder's place is refused |
| `attach_detach_pragma_vacuum_are_refused` | each by the keyword rule alone, by the authorizer alone and by the limit alone (each on the open connection with the others taken off by the test); `VACUUM INTO` writes no file anywhere |
| `no_other_file_is_ever_opened` | a table of attempts: `ATTACH` with a path, a URI and `''`; `pragma_database_list`, `pragma_table_info` as table functions; `load_extension`; `fts3_tokenizer`; `CREATE VIRTUAL TABLE` for each compiled-in module; `CREATE TEMP TABLE`; `sqlite_dbpage`; a second statement after `;`; a comment before `PRAGMA`. Each is `denied` (or `syntax` where SQLite refuses before it asks: its own tables, a table this build has not, such a function or table inside a view) and the folder holds only the expected files |
| `function_allowlist` | every function on the list runs; a name not on it is denied; the list is compared with the functions the linked library reports, so a new SQLite function is denied until someone adds it |
| `size_limit_holds`, `journal_never_passes_the_database` | a recursive insert stops at `full` with the file at or under the limit; raising the limit lets it go on; the journal's largest size in a write is at most the database's and 1 % |
| `disk_low_refuses_writes` | with a scripted free-space reader under the floor every write is `disk_low` and reads go on |
| `no_table_or_index_brings_a_refused_function` | every refused function in a generated column, `CHECK`, `DEFAULT`, index, view, and each by `ALTER`: none can be made; a batch with one leaves nothing |
| `views_are_refused` | the doubling chain cannot be made; one that lies in the file is not read, and the tables beside it are |
| `one_long_step_is_stopped` | with the progress handler off a long statement and a `count(*)` still end as `timeout`, and a write is rolled back |
| `no_write_without_room_for_its_answer`, `a_place_is_kept_for_an_answer` | with a queue full by number or by size the row is not stored; with one place it is, and the plugin is told |
| `stored_tables_at_the_limits_open` | tables at today's numbers, written out in the test, open as `ok` |
| `a_crash_in_the_first_write_is_no_damage` | zeros beside a real journal open as `new`; junk beside junk is `damaged` |
| `slow_statement_is_stopped` | a cross join that never ends answers `timeout` inside its budget; the plugin is not `Failed`; the next statement runs |
| `write_clock`, `write_clock_survives_a_restart` | 60 a minute, 3 s in 60 s, the day's 600 s; a damaged `usage.json` is used up |
| `stop_closes_and_rolls_back` | failed, blocked, off, grant change: the interrupt stops a running statement, the connection is gone, an open batch left nothing |
| `rows_are_paged` | 500 rows and 256 KiB, `truncated`; no statement is open after the event |
| `batch_is_all_or_nothing`, `migrate_steps` | a failing third statement leaves nothing; `wrong_schema`; a stopped migration keeps the old number; `to` above `data_schema` is refused |
| `newer_schema_refuses_everything` | a file at 5 under a manifest at 3: every action `newer_schema`, the file's bytes unchanged |
| `damaged_file_is_set_aside` | a file of junk, and a valid file cut in half: `damaged`, `damaged.db` there, no new file, the other plugin of the test goes on |
| `no_sql_text_in_host_output` | a marker in statements, values and rows is in no `Debug`, error, audit entry or diagnostics text |
| `values_round_trip` | null, whole numbers at the ends of the safe range and beyond, reals, non-finite, text with every class of character, bytes |
| `cli_links_no_sqlite` | the two names in `no_http.rs`' list (its one test) and in `cli-deps` |

#### 22.9.7 Older rule replaced: "no SQLite"

[sc-telemetry-port.md](sc-telemetry-port.md) decided for the app's run history "capped JSON
with Clear; no SQLite" and "never port" for the source's `statsdb.py`. That stands **for what
is built** and for this task. What changes is the reason it gave by silence: a database is no
longer ruled out as a dependency, because plugins get one. Moving the app's own history to a
SQLite file of its own (never a plugin's, never queried by a plugin) is a later task with an
import of the JSON files, a way back, and its own privacy rows; it must also keep SQLite out of
the CLI, which today links `starorg-telemetry`.

#### 22.9.8 As built (S9e, 2026-12-29)

- **What was not verified and is now, by test:** `VACUUM` and `VACUUM INTO` fail with attached
  databases at 0, and the authorizer sees them as `Attach` too; the `pragma_*` table functions
  reach the authorizer as `Read`, with the name **as the statement wrote it** and without a
  schema when no column is read, so names are compared without case and "no schema" is no pass;
  `json_each` and `json_tree` go through; the two function lists together are what the library
  reports, and so is the module list, so a new SQLite fails a test until somebody has looked.
- **What was wrong and is closed:** the eight functions above, the trigger depth, the planted
  `-wal`, the switch that does not exist, the 1000 steps (each marked in place).
- **What the review of the same day found** and is closed: a refused function by `ALTER`, views,
  `count(*)`, a stored write told as `busy`, the crash in the first write (22.9.4, 22.9.3, 22.9.5);
  and the limits of the connection are part of the file format, so they may only grow.
- **`ALTER` needs more than the brief said.** SQLite runs statements of its own for it, and the
  authorizer is asked about each: writes to `sqlite_master`, reads of `sqlite_temp_master`,
  functions named `sqlite_rename_*`. So the decision knows whose statement is compiled (host,
  rows, schema, alter), and those answers are yes only there. SQLite refuses the same functions
  to every statement text itself.
- **A refused function is an ordinary error to SQLite**, not "not authorized": the authorizer
  leaves a mark, and the mark makes the class `denied`.
- **Every write is one transaction of the host's**, a single `sql` too, so `OR FAIL`,
  `OR ROLLBACK` and a foreign key found at the end leave nothing. `RETURNING` gives rows in an
  `sql` and is run to its end; in a batch its rows are dropped.
- **The stop waits for the worker**, so the file is closed before the plugin counts as ended and
  can be renamed or deleted on Windows.
- **The charge** of a row whose stub has `data` is 4 MiB more (22.12): `DATABASE_CHARGE`.
- `THIRD_PARTY_NOTICES.md` lists default features only, as for the engine: SQLite and the three
  crates come in when `sandbox` is on in a shipped build and `scripts/gen-notices.sh` names it.

### 22.10 Cockpit content in a plugin package (second amendment, 2026-12-29)

Owner, 2026-12-29: "plugins should also be able to add new cockpit layouts and themes and
widgets". This answers the content half of question 10 of 22.8 as it stood.

**It is a content pack inside the package.** The [content packs](v2-content-packs.md) spec
already says a plugin may carry pack content, "checked as a pack; the plugin gains nothing by
it", and the designer already reads packs (`app/src/lib/designer/packItems.ts`: every
`packs_documents` answer goes through the import preview, `readShareText` and `buildPreview`
of `share.ts` with `keepDangerous: false`, then `parsePanel` and `parseLook`). So: **no new
format, no new reader in the window, no drawing language.** A layout is a `mfd` share document
(`designs.ts`), a theme is a look (`look.ts`), a widget is a panel (`panel.ts`).

| What | Rule |
|---|---|
| In the package | `content/looks/<name>.json`, `content/panels/<name>.json`, `content/mfds/<name>.json`, and since 22.15.12 `content/overlays/<name>.json`. `<name>`: `a-z 0-9 -`, 1 to 40, starts with a letter or digit, no Windows device name. At most 24 documents (p), each UTF-8 JSON holding one object of at most 256 KiB (the packs' cap), 2 MiB together (p). Anything else under `content/` refuses the package. Not accepted: sounds, bars, icons, fonts, images, markup, script, a URL |
| Package limits | `MAX_FILES` 16 becomes 32; `MAX_UNPACKED` 5 MiB becomes 8 MiB; `MAX_PACKED` stays 8 MiB |
| Manifest | `[capabilities] content = ["looks", "panels", "mfds"]`: the kinds the package brings. A folder without its kind, or a kind without a file, refuses the package. The ceiling of the row says which kinds the id may bring |
| Signed | the documents are members of the signed package, so they change only with a version, through the update review |
| A package with only content | has no `plugin.wasm` and no other capability, except `opens` (22.16). Nothing runs: no runner, no memory, no queue. `plugin.wasm` becomes optional in the reader **only** when `content`, with or without `opens`, is the manifest's only capability; in every other case it stays required |
| Listed | through the designer's existing hand-off: `packs_documents` also returns the documents of every sandboxed plugin that is installed, on, not blocked, not held (22.6) and whose hash checks. `pack` is the plugin id, `pack_name` the **stub's** name (compiled in, never a word from the package), and a new field `plugin = true` makes the group read "Plugin: <name>" |
| Ids | fixed by the host: the first 16 hex digits of SHA-256 over plugin id, kind and file name. So a design keeps pointing at an item across updates and a reinstall, and two plugins cannot take one id. An id that is a built-in's or another item's is refused as for packs |
| Buttons and keys | exactly an import's: dangerous actions are removed (there is no "keep" for a plugin's item), every remaining button is listed as "label: real action name" in the install and update review, and a press goes through the gates a press of the player's own panel goes through. **Nothing in content presses anything by itself**: a panel document has no timer, no rule that acts, and no binding |
| The player's own copies | a duplicate of a look, panel or layout is the player's and is stored with theirs, so it survives plugin off, update and uninstall (packs section 4) |
| A used item whose plugin is off, blocked or gone | stays in place and says "missing: <plugin>: <item>" (`pack_items`, `missingLabel`); nothing is rewritten |
| Install line | "Cockpit content: 2 themes, 3 widgets and 1 layout for the designer. They are data that StarOrg Codex draws." Then the buttons |
| Update review | names each item that is new, changed (by its hash) or gone, and lists the buttons of new and changed panels again. A new kind is "more" |
| Text | names and labels are cleaned and capped by the readers (`cleanText`), as for any import |

What a new **drawing** needs (a shape no existing part can make) is not designed here: a small
closed list of shapes in the panel format, later.

#### 22.10.1 As built (S9f, 2026-12-29)

- **The review's preview is not a command of its own.** The review S10 made already carries the
  JSON text of every new or changed panel and layout (`PluginReviewContent.document`), under its
  ticket. The window reads each text with the importer and lists the buttons: `reviewButtons` in
  `packItems.ts` gives, for each document, every control as label, real action, "says something
  else than its action" and "taken out" (dangerous). S11 draws that list. **(12-29, review)** Each
  list also carries the review row's own kind and signed file name (`kind`, `file`): S11 heads it
  with those, since two documents may give themselves one name.
- A document's item id is `SHA-256(plugin id, 0, kind, 0, file name)`, first 16 hex digits. The
  documents of plugins come after the packs' in the answer, and one whose id is taken already is
  left out there; the designer refuses it a second time, as for packs.
- `PackDocument.plugin` is in every build's contract (`false` for a pack). A build without
  `sandbox` never has a `true`. The window hears of a change through the packs' own event.
- "Plugin: <name>" is the label in the designer's lists, the look picker, the screen lists, the
  parts lists and the share dialog; plugins come after the packs.
- Checked: no path leads from a document to a press without the player's click. The one
  component that can press is the app's own button, behind "Allow game actions"; a button's
  `state` and a stepper's `signal` only change what is shown; page logic only changes the page.

### 22.11 A plugin's own live values (second amendment, 2026-12-29)

So that a widget from a plugin can show something the plugin worked out. This replaces the
`publish` row of 22.4.6 for this one use; **the manifest key `publish` stays refused in every
package**, because it means owning a whole family of the catalogue.

**The smallest thing that works: values that are not signals.**

- The catalogue is a compile-time list (`starorg-signals`, `SignalId`) and the bus carries
  only its entries. A plugin's values are **not** added to it and are **never put on the
  bus**. They live in one small host map, "plugin values". That one fact is the whole
  isolation: whatever reads the bus cannot see them, without a rule to forget. That is alert
  rules and their sounds and callouts, device lights and bindings, the trigger gate, other
  plugins' `signals`, the bridge, the MCP server, the relay's filter, the LAN view's answer
  and the stream overlay's.
- **Namespace.** A value's id is `plugin.<slug>.<name>`: `<slug>` is the last part of the
  plugin id and `<name>` is `a-z 0-9 _`, 1 to 24. It fits the designer's id grammar
  (`rules.ts`, `SIGNAL_ID_RE`), so a panel document binds it like a signal and no format
  changes. No family of the catalogue is or may become `plugin` (a test in
  `starorg-signals` and one in `gen-signals.ts`). A row whose ceiling has `values` has a last
  id part of `a-z 0-9 _`, 2 to 24, that no other row has (table test).
- **Declared in the manifest**, with type and unit, at most 32 (p):

```toml
[capabilities]
values = 4                      # new: how many values this package declares; the ceiling is a count

[values.queue]                  # id: plugin.<slug>.queue
kind = "number"                 # "bool", "number", "count", "state" or "text"
unit = "s"                      # one of the catalogue's units; "" when absent
min  = 0
max  = 3600
[values.mode]
kind = "state"
keys = ["IDLE", "BUSY"]         # at most 8, A-Z 0-9 _, 1 to 16
[values.note]
kind = "text"
max_chars = 32                  # at most 48 (p)
```

  Not offered: alert kinds, pulses, times and ratio lists (they have meanings in the app that a
  plugin must not borrow). Grant string `values:<count>`.
- **Published** with the action `value_set { values: [{ name, v }] }`, at most 16 in one
  action and 20 actions a second (p); more is dropped and counted, nobody fails. The host
  checks each against its declaration: a number is finite and inside `min` and `max`, a state
  is one of the keys, a text is cleaned by the packs' text rule and cut to its cap. A value
  that fails reads N/A and is counted. An undeclared name is dropped and counted. The host
  keeps the latest of each.
- **What a part shows.** The window gets them in a block of its own beside the signals
  (`plugin_values` in the `telemetry_signals` answer, and the declarations through one
  command), and `readSignal` maps: the plugin is not installed or does not declare the name,
  "Plugin not installed" (a new reading); the plugin is off, stopped, blocked or failed,
  **N/A**; running and not set yet, NO DATA; a value of the wrong kind, N/A. When an instance
  ends for any reason, the host clears its values at once. The existing parts draw them by
  kind as they draw a signal of that kind (gauge, bar, text, lamp, list; not a chart: 22.11.1): **panels stay
  drawn by the app.**
- **Where they are shown: this PC's own windows, in the first build.** The main window and
  the display window. **Not** paired LAN devices, the stream overlay, the bridge, the MCP
  server or the relay: the block is left out of every other answer (test), and a part there
  reads "Not shown here". The reason is not caution for its own sake: a plugin with `log` may
  put another player's name in a text value, and on a stream or a phone that is player data
  leaving the PC without the louder line of 22.5. Whether to add a switch for LAN devices and
  the overlay is question 14; the bridge and the relay are recommended never.
- **So that a value cannot pass for a game reading**
  - it cannot have a catalogue id, and the signal picker lists it under "Plugin: <name>",
    never among the game's;
  - a panel in which any part reads a plugin value says "from <plugin name>" on its title
    line, written by the app from the stub's name; no look and no document can remove it;
  - a plugin value is refused in every rule of a document (`validateRule`: a part's `when`, a
    stack's cases, a page that follows a signal). Only a part's own tones may use it, which
    change a colour. So a plugin cannot switch a page or swap a part under the player's
    pointer just before a click;
  - it is on nothing that acts or leaves (first bullet).
- A plugin with `values` and no content is allowed: the player builds the widget.

#### 22.11.1 As built (S9g, 2026-12-29)

- **Manifest.** `min` and `max` must be there for a `number`, finite and in order: a value with
  no range could not be checked, nor drawn as a bar. `max_chars` may be left out (48). A package's
  count must equal its `[values.*]` tables; only the app's own stub, which is a ceiling, may have
  a count alone.
- **The block is always in the answer for this PC's own windows**, empty where no plugin runs or
  the build has none: its absence is what "Not shown here" is read from. In it `null` is "not set
  yet"; an id that is declared and not in it reads N/A (off, stopped, blocked, failed). Text and
  key are encoded as a signal's.
- **The declarations** come from the command `plugin_values`, for the main and the display window:
  id, slug, the stub's name, installed or not, and what is declared. An id whose slug the app
  does not know is "from a plugin".
- **Charts and history lines do not take a plugin's value**, against the list above: both draw
  only the series the app itself keeps, and none is kept of these.
- **"from <name>"** is drawn beside the title, or on a line under it where the title would be cut.
  Its plate is the look's background made opaque, its ink black or white, whichever reads better
  (at least 4.5 to 1), its type fixed at 11 px in the plain face, so a look with one colour for
  everything cannot hide it. A panel drawn without a title keeps this one line. It counts every
  part in every arrangement, also those a rule hides now. Drawn and measured under all built-in
  looks and one made to hide it.
- **Rules** are refused in the Rust twin (`designer/rules.rs`) as well, by shared cases in
  `fixtures/designer-rules.json`. The rule view of an answer (`toRuleValues`) never has a
  `plugin.` id, so a rule that got past the check would hold for nothing.
- **(12-29, review) A button whose `state` is a plugin's value** always has the line "Press: <real
  action>" where its label says something else, whatever the value reads. The note "State unknown"
  gives way to it. As for every key, a tile too small for the line
  shows the real action as the key's name instead (12-29).
- **(12-29, review) The declarations are read again** when the installed package files change (the
  host's `plugins` event, compared by file hash and install time) or when the set of values in the
  signals answer does; a plugin's status alone asks for nothing. Asks within 300 ms are one read,
  and a later one never puts it off (`pluginFollow.ts`).
- **(12-29, review)** A test refuses a call of `telemetry_signals()`, the one answer with the block,
  in the LAN view, both overlays, the bridge, the relay, the MCP server and the devices.
  **(12-29)** The same test and its word list cover the answer's second block, `pc_values` (this PC's place,
  destination and climb height: [panel designer](v2-panel-designer.md)).
- The slot table refuses a row with `values` whose last id part cannot be a slug, or whose last id
  part another row has too, with or without values there.
- The text rule of the packs moved to `starorg-plugin-host` (`text.rs`), one function for both.

### 22.12 Memory, and what the engine's review found (second amendment, 2026-12-29)

**Memory.** The numbers are the assistant's proposal of 2026-12-29; the owner did not object
and has not confirmed them. They replace "`memory`: 32 MiB when not said" and "the memory caps
of all rows add up to at most 256 MiB" in 22.2.

What one plugin can really hold, from the engine's review (S2):

| Part | Size |
|---|---|
| The guest's memory | up to its cap |
| The host's buffer for that memory | may reserve up to the cap again |
| The translated code | about 12 bytes for each byte of the module (about 45 MiB for a 4 MiB module) |
| The module's bytes | its size |

So a plugin is charged **twice its memory cap plus 13 times its module cap**, and 4 MiB more
when its ceiling has `data` (the database's cache and one page of rows).

| Rule | Value (p) |
|---|---|
| A row's memory cap | **16 MiB** when the row does not say; at most 64 MiB |
| A manifest asks | `memory = "64MiB"` (new key, grant string `memory:<bytes>`): at most the row's cap; absent means 16 MiB or the row's cap, whichever is smaller. Above 16 MiB the review has the line "Memory: up to 64 MiB while it runs", and more than before is "more" in an update |
| A row's module cap (new field `wasm`) | 1 MiB when the row does not say; at most 4 MiB (section 7). The package reader refuses a larger `plugin.wasm` for that id |
| All rows, charged as above | at most **256 MiB**: a test over the table, as before, so every row can still always start and there is no "full" state |

Examples: a row at the defaults is charged 45 MiB (five of them fit); a row at 64 MiB with a
4 MiB module is charged 180 MiB (one of those and one default row fit). Eight rows at the
defaults would be 360 MiB and do not fit: the limit of 8 rows stays as an upper bound, and the
charge test is what decides. The engine's test
measures the real reservation of a full memory once and writes it here; if the buffer reserves
less than the cap again, the factor comes down.

**Rules for the runner (S9a), from the engine's review**

- When a plugin is failed, blocked or switched off, the whole `Sandbox` **and** its `Module`
  are dropped, so the translated code is freed too.
- The stop flag is checked again **before each action of an answer is carried out**, not only
  between fuel slices.
- Every call into the engine is wrapped in `catch_unwind`; a panic is `Failed` for that id.
- `so_free` is called for the head, the body and the answer, and never for a length of 0.
  `so_alloc` returning 0 is "no room" (`NoRoom`), a refusal, not a trap.

**A line that was out of date.** Section 9 says of `starorg-plugin-api` "only the app and the
plugin host may depend on it". `starorg-plugin-wasm` depends on it as well (`AGENTS.md`, the
rows of both crates).

### 22.13 The second amendment attacked once

Against 22.9 to 22.12, by a signed plugin that is hostile or only careless. "Closed" means a
rule above with a test; the rest is said.

| Attack | Answer |
|---|---|
| Fill the disk with the database | the user's limit through `max_page_count` (default 50 MiB); the journal at most as much again and 1 %; writes refused under 4 GiB free; nothing raises a limit but the user. Eight plugins at the default are 400 MiB. **Closed** |
| Fill the disk beside the database | no temp tables; one `damaged.db` at most; `usage.json` is the host's. **Residual:** a sort's temporary file in the system's temp folder for as long as one statement runs (22.9.4) |
| Fill the disk by staying after uninstall | kept data is listed with its size and Delete; **closed**, by the user |
| Wear the disk | 60 writing statements a minute, 3 s of writing in 60 s, 600 s a day, persisted. **Closed as a share of time**, not as bytes (the wrapper cannot count them) |
| A query that never ends | progress handler and interrupt, 250 ms; 2 s in 10 s for all SQL; its own thread; the functions that can run long inside one step, and views, which take their time while compiling, are refused. The plugin is told, not failed. **Closed**, but for the single steps of 22.9.4 |
| Memory through SQL | value length 1 MiB, cache 2 MiB, 500 rows or 256 KiB a page, no cursor kept, limits on depth and counts. **Residual:** SQLite has no heap limit for one connection that safe code can set; a statement that builds many 1 MiB values at once is bounded by its 250 ms |
| SQL that reaches another file | keyword rule, authorizer and the attach limit, each alone (`attach_detach_pragma_vacuum_are_refused`, `no_other_file_is_ever_opened`); no extension, no virtual table, no temp schema, no pragma; the path is the host's. **Closed** |
| SQL that reads the app's or another plugin's data | there is no shared file and no second database in the connection. **Closed** |
| A memory-safety bug in SQLite | **Residual**, the largest of this amendment (22.9.1). Cut down, not closed |
| A crafted or damaged database file put in the folder by something else | set aside as `damaged` when SQLite notices; `DEFENSIVE` and `TRUSTED_SCHEMA` off for what it does not notice; no `-wal` is ever read (a planted one is removed before the file is opened). Same-user software can do worse elsewhere; not a plugin's attack |
| A newer plugin's data under an older package | `newer_schema`, nothing written. **Closed** |
| A value that looks like a game reading | own namespace, "from <plugin>" on the title line, the picker's group, not in rules. **Closed for ids and rules. Residual:** a panel is free to print the word "Hull" beside its own number; the title line is what tells the player |
| A value that fires an alert, a light, a key or leaves the PC | not on the bus, not in any other answer. **Closed** by construction, with the test `plugin_values_are_on_no_bus_and_in_no_other_answer` |
| A value used to move a button under the pointer | refused in rules. **Closed** |
| Flood of values | 20 actions a second, 16 values each, latest wins; the window polls as today. **Closed** |
| Content that presses game keys | no document acts by itself; dangerous buttons are always removed; each other button is listed with its real action at install and at every update that changes its panel; a press is the player's click through the existing gates. **Closed. Residual:** a button's label is the plugin's word, as for any import; the review's list is the check |
| Content that changes under the player | only with a version, in the update review, item by item. **Closed** |
| Content that takes another item's place | host-made ids; refused when taken. **Closed** |
| Hostile text in content or values | the existing cleaners, caps, no markup anywhere. **Closed** |
| A content-only package that brings code | `plugin.wasm` may be absent only when `content` is the only capability, and then nothing can run. **Closed** |
| More memory than the totals say | the charge counts the buffer and the translated code; table test. **Open until measured** (22.12) |

**Found by this pass and changed above:** the first draft used a write-ahead log (replaced:
unbounded inside a transaction, two more files); limited writes by bytes (the wrapper cannot
count them: now time); let plugin values into rules (a page could be switched under a click);
sent values to LAN devices and the overlay like signals (player names could leave: now this
PC's windows only); let a cursor stay open between events (a forgotten one would hold a lock);
and deleted data at uninstall by default.

### 22.14 Windows (review of 2026-12-29)

What Windows does otherwise, and what the code does about it:

- **A file that another program holds** (a virus scanner reads every new file, a backup or a sync
  client shares with nobody) cannot be renamed, replaced, removed or, at times, opened. Installing,
  uninstalling, the key-value file, the damaged-database rename and the reading of a package at its
  start wait for it, for 5 s at most (`starorg_core::fsutil::retry_locked`; it tries once on Linux).
- **A reinstall of the same version** moves the old copy aside and puts it back when the new one
  cannot be placed or listed. An old version's folder that will not go is no error of an update;
  the next install removes it.
- **An uninstall whose files cannot be removed** still deletes the saved data as answered and ends
  what the app keeps for the plugin, then reports the file. The entry is gone, so nothing runs.
- **A list that could not be opened** (`installed.toml`, `index-state.json`) stops the plugins as
  before, but is read again at every look, not only when its time or size changes. "Remove all"
  is refused for such a list, and looks once more right before it would replace a damaged one.
- **The day's counts** (`usage`, data time) are waited for too; one short lock no longer uses up
  the day.
- **A database path of 260 characters or more** goes to SQLite in the `\\?\` form.
- **Free space** is read for the disk where the folder really is, also behind a junction. **Not
  covered:** a data folder on a network drive or a `subst` drive is on no disk that `sysinfo`
  lists, so it counts as no space and every database write answers `disk_low`. The usual folder
  under `%APPDATA%` can be on such a drive only when a company moves it there.
- **The log redaction** knows the folder names of both `HOME` and `USERPROFILE`.

**Proven from Linux:** compiled and linted for `x86_64-pc-windows-gnu` (default, `sandbox`,
`sandbox,store`), and the tests of the sandbox crates and the app's plugin tests run as Windows
programs under Wine. Two tests fail there and only there, `free_space_of_a_folder` and
`free_space_is_read_and_kept_for_a_while`: Wine gives no drive type for a volume path, so
`sysinfo` lists no disk. A third, older one of the telemetry replay fails under Wine too: Wine
keeps a deleted file in its folder until the last reader closes it. **Only a Windows PC or the CI job can show:** the free-space reading, the
MSVC build, real scanner locks, the file and question dialogs, the app window, and downloads with
Windows' own certificates.

### 22.15 Private plugins (amendment of 2026-12-30, changed on 2026-12-31)

A plugin that is not published and that StarOrg never sees: its author signs it with a key of their
own, and whoever trusts the author installs the file. The window calls them **Plugins from a file**.
The feature `sandbox` is in the app's `default` since 2.3; sign-in is in 22.15.8, the page and the tools in 22.15.11.

**What stays as it was.** A file without a signature is refused. No repository can be added: a
file the user picks is the only source. No package draws anything or calls the system. The id
prefix `tools.starorg.` belongs to this app's own plugins.

**Owner's change (2026-12-31): "allow users to add plugins via a zip file or a new starorg
extension".** Until then a private plugin was for its own author: Developer tools on, and the key
added by hand first. Now:

- A plugin file ends in `.starorg` or `.zip`, one format. It may carry its maker's public key as a
  third entry, `<name>.pub` (at most 1 KiB, same name as the package).
- A file signed by a key that is not on this PC, and that brings this key, is reviewed as from a **new
  maker**. The key is held to every rule of one added by hand (reserved keys, twin ids, four at
  most), the signature must be that key's, and the private maximum, the reserved ids and the pin of
  an id to its first key hold as ever. A key in a file never stands in for a known one.
- Nothing is stored before the yes in the system's dialog. Then the key and the plugin's row go on
  the list in one write; if the package cannot be written, both go again. The key is called by the
  plugin's own id. If the key came on the list by other means during the review, the review is over.
- Developer tools has no say in private plugins any more. It still has for plugins of the official
  list (22.6).
- Not done: a double click on a `.starorg` file does not open the app. That is the next step.

**Owner's decisions (2026-12-30, the first two rows changed on 2026-12-31).**

| Question | Decision |
|---|---|
| Who sees it | Everybody, outside the Store build; before 12-31 only with Developer tools on |
| Whose key | The user's own or that of somebody they trust; it may come in the file. Before 12-31 added by hand only |
| How many | Two slots |
| `log = "raw"` | Never for a private plugin; `redacted` at most |
| A PC without a system keyring | No private plugins there |
| Removing a key | Uninstalls what it signed; whether the saved data stays is asked |
| Words from the package | None are shown as the app's. The user's name for the key and the package's own id are; since 22.15.12 also the names of its content and the words of its options, marked as its own; **(22.16)** and the labels of its links and buttons, in quotes |
| Cockpit content and live values | Yes: themes, widgets, screen and overlay templates, and widgets with the plugin's own data (22.15.12) |
| The same version with other bytes | Allowed, as an update with a full review |
| The way back from a sign-in, and the form of the exchange | Declared in the manifest (22.15.8) |
| Microsoft Store build | Off, by a constant |
| Blocking a key id from StarOrg's list | Not in this work (22.15.9) |

#### 22.15.1 Two slots, and the slot's id as an alias

The registry is closed at the start (22.2), so a private plugin gets a place that was there
already: the rows `tools.starorg.private1` and `tools.starorg.private2`, the same in every build.
A row has a stub manifest, no keys and no repository. It counts as a third party's.

**Everything in the app knows the slot's id only**: the registry, `installed.toml`, the folders of
packages and data, day counts, the audit list, Activity, the diagnostics report, `PluginInfo`, the
switches in `config.toml`. The package's own id (`com.example.bridge`) is in the signed file and in
`private.toml`, and is shown by a review, the system dialogs and the command `private_keys`, which
only the main window may call. So it is in no log, report, stream or request, because nothing that
writes one has it. Test `private_id_is_in_no_output` plants a made-up id, key name and text and
looks for them.

A slot is taken while a plugin is installed in it **or saved data of one is kept in it**. Kept data
is never handed to another plugin and never deleted for one. A new plugin in a freed slot starts
with every switch off and nothing saved.

#### 22.15.2 The keys: `plugins/private.toml`

```toml
mac = "<64 hex>"                    # HMAC-SHA-256 of every byte after this line
format = 1
counter = 7                         # one more at every write

[[key]]
id = "0123456789ABCDEF"
key = "RW..."                       # the public key line of minisign
label = "my key"                    # the user's words
added = "2026-12-30T12:00:00Z"

[[plugin]]                          # one for each id that was ever installed
slot = "tools.starorg.private1"     # only while it is installed or its data is kept
own_id = "com.example.bridge"
key = "0123456789ABCDEF"            # the first key that installed this id
key_sha256 = "<64 hex>"             # of that whole public key
floor = "0.3.1"                     # the highest version that was installed
floor_sha256 = "<64 hex>"
unverified = true                   # only after "start anew", see below
```

- The key of the MAC and the last counter are in the system's keyring (one entry). A file that
  does not fit them, does not parse, is an older copy, or is gone while the keyring has an entry,
  counts as **no keys**: every private plugin stops (`private_keys_unreadable`) and nothing is
  written over by itself. "Start the list of keys anew" is the user's answer to it: a system
  dialog, all keys removed, all private plugins uninstalled, the data kept or deleted as answered.
  The rows that still read stay, as `unverified`: nobody vouches for them, so one that names
  another key or a higher floor does not refuse an install for good. The review says it in a box of
  its own, and the user's yes replaces the row. Saved data whose slot no row names any more goes to
  no plugin; the dialog and the page say that instead of "it is there again".
- **The keyring may ask the user for a password**, for as long as they take. It is read on a thread
  of its own; whoever asks waits 2 s at most, once, and gets `needs_keyring`. When the answer comes
  the plugin host looks again and the plugins start. A keyring that said no is asked again only by
  something the user does: **Try again** (`private_keys_retry`), adding a key, an install. Reading
  the page never brings the prompt back.
- At most 4 keys. The app updater's key and every key of a compiled-in row are refused.
- **An id belongs to the first key that installed it**, also after an uninstall and after the key
  was removed. Another key's package with that id is refused. The 8 bytes of a key id can be chosen
  by whoever makes a key, so the whole key counts (`key_sha256`): one with the id of a known key is
  not added, and the dialog that adds a key shows its fingerprint.
- **No version below `floor`** comes back, also after an uninstall. The same version with other
  bytes is an update and its review says so: an author rebuilds without a new number, and there is
  no published list that could tie a version to one file.
- An id is refused when it is under a reserved prefix or is the id of any plugin of this app.
- A key can be removed, and the list started anew, also when `installed.toml` does not read. What
  could not be uninstalled then is said, and does not run without its key.

**Adding a key by hand** needs a yes in a system dialog that the backend opens; the
command has no field for a yes. The dialog names the key and says whose code it lets in, that
StarOrg has not checked it and cannot stop it, and to add only one's own key or that of somebody one
trusts. A key that came in a file is asked about in the install's own dialog, which says the same. **Removing one** asks the same way and uninstalls what it signed. The dialog is a yes or a
no; whether the saved data stays is an argument the command cannot do without, and the dialog's
button names it.

#### 22.15.3 The package

One path in: the bundle reader, the package reader, the limits and the engine of every package
(22.6). The signature is checked with the user's keys only for a file whose key id is no
compiled-in row's, and a file from a key that is neither on this PC nor in the file is refused before its
manifest is read. **(12-31)** With a new maker's key the manifest is read after that key's signature
holds: the signature then says only that file and key belong together, not who made them. Then the **private maximum** stands where a slot's ceiling stands
(`within_private_maximum`):

| Capability | A private plugin |
|---|---|
| `kind` | `sink` |
| `depends` | nothing, or Live telemetry as `requires` |
| `log` | up to `redacted` |
| `net` | up to 2 entries; a host where anybody can have a place needs a path of its own |
| `storage`, `data` | up to 1 MiB; up to 10 GiB, with 50 MiB until the user raises it |
| `sign_in`, `secrets` | yes, at one of its own hosts (22.15.8), or it is not installed; `token` only |
| `links`, `opens` | yes (22.16); an address on a shared host needs a path |
| memory, module | 16 MiB, 1 MiB |
| bytes sent a day | 16 MiB (proposal: no use is measured) |
| `content`, `values` | every kind; up to 32; the limits of 22.10 and 22.11 (22.15.12) |
| `[settings]` | up to 8 `bool`, default off (22.15.12) |
| everything else | never: `raw`, `user_origin`, `shared`, `team`, more `memory`, `signals`, `actions`, `hid`, `publish`, `screen`, `frames`, `trusted`, another signal source |

A new capability is refused until somebody adds it here: the function names every field.

`installed.toml` is **format 3**: `origin` can be `private`, and the signer is then a key of the
user's. The entry must agree with `private.toml` in version, bytes, key and slot, or the plugin does
not start (`not_the_installed`): the grants of an entry are as open to other programs as those of
every plugin (22.5), but what code runs is not. The package is held to the maximum again at every
start.

#### 22.15.4 The review

As for every package (22.5), with these differences:

- First, in a box: "Private plugin. StarOrg has not seen or checked this file. It is signed with
  the key "my key" (0123456789ABCDEF), which you trust." For a new maker: "It is the first one from
  this maker on this PC (key …). Only install it if you trust whoever gave it to you.", and a second
  box **New maker** with the key's fingerprint. The system dialog has the fingerprint too, and what a
  yes to the key lets in. Then its own id, version and the start of its hash.
- **Every** install and update ends in a system dialog, also without the pair of player data and a
  way out. With the pair the louder dialog comes as well.
- The row's name is "Private plugin 1".

#### 22.15.5 States, and the official list

The official list has no say: it is not read for a private slot, no request names one, and no
block, withdrawal, minimum or age of the list stops one. `min_app` holds, at the install and at
every start. A damaged `installed.toml` stops private plugins like all. So does a damaged
`index-state.json` in an app with a row for the official list's plugins; an app without one does
not read that file, because it could not repair it either (the fresh list would have nothing to
answer for).

| State | When |
|---|---|
| `needs_keyring` | the keyring does not answer |
| `private_keys_unreadable`, `private_keys_not_opened` | see 22.15.2; the second is a file that another program holds |
| `private_key_gone` | its key is not on the list |
| `not_the_installed` | the entry and the list of keys do not agree |

`plugins_list` has the empty private rows too, so that the window can offer Install from a file; the
Store build leaves them out. The keyring is asked only where there is a list of keys or a private
plugin is installed, or when the user picks a file or adds a key.
What a row "is used by" names a private plugin only while one is installed there and shown.

In the Microsoft Store build (`PRIVATE_IN_STORE`, a constant) the rows are `Unavailable`, the
commands refuse, and neither `private.toml` nor the keyring is read.

#### 22.15.6 Two additions to api `"1"`, for every sandboxed plugin

- **The game.** `start.game_running` and the event `game {running}`, both only with `log` at any
  level. The log cannot say it: a crash writes no line. The log service asks the process list at
  its 5 s look, on a thread of its own, and tells a change once. `game_running` is absent when it is
  not known (no folder of the game is set).
- **Its switches.** `start.options`: every bool setting of the row's stub (at most 16) and its
  value now, and since 22.15.12 those a private package declares. A change ends the instance with `stop
  settings_change` and a fresh one gets the new values. The private rows have one: **Sharing**,
  off at first. It tells the plugin what the user wants; what holds a plugin back is its grants
  and its own switch.

#### 22.15.7 Threats

| Threat | What stands against it |
|---|---|
| Somebody is talked into installing a stranger's plugin | The private maximum: the redacted log, never the raw one, to two named hosts, with a day's cap. The box **New maker** and a system dialog that say what it can do and that nobody checked it; the louder second dialog with log and net. **Accepted (12-31):** one press and a yes are enough, where before it took Developer tools and a pasted key |
| A file carries a key to pass as a known maker's | A known key's file is read with the known key; another key for a pinned id, and a twin of a known key id, are refused. The name shown for a new maker is the plugin's own id, which anybody can choose: the fingerprint is what counts |
| A private key is stolen | Nothing installs or updates by itself. The user removes the key, which uninstalls, and signs again with a new one |
| A package made to do harm | The same reader, limits and engine as every package; no signature by a known key, no look at the manifest |
| Another program, or a restored backup, plants a key or brings an old file back | The MAC and the counter, whose key is in the keyring. **Not covered:** a program that runs as the user and may read the keyring can do what the app can |
| A plugin starts a sign-in, or keeps something else as one | One press of Connect opens the browser once, within 2 minutes; `secret_set` takes only what stands in the answer of this sign-in |
| Another program on the PC takes the way back from the browser | The port is random and closed after one answer; path and state must be right; the code is worth nothing without the verifier, which only the plugin has |
| A private id, host or key name gets out | The alias of 22.15.1; no request for the official list names a slot |
| A private plugin passes as StarOrg's | No word of the package is shown as the app's (content and options are under its place's name, 22.15.12); third party; its id cannot begin with `tools.starorg.` |
| One private plugin reads another's data | Files, counts and secrets hang on the slot's id; a slot with kept data is not free |
| A damaged list is used to get rid of the floor | Starting anew keeps the rows it can still read. A list that is truly gone takes its floors with it; its plugins are uninstalled then |

#### 22.15.8 Sign-in at a named host, and what is kept

A plugin without `user_origin` signs in at a host it names. The table is in the manifest
(`Rule::SignIn`):

```toml
[capabilities]
net     = ["api.example.org"]
sign_in = true
secrets = ["token"]

[sign_in]
host       = "api.example.org"     # one of `net`
login      = "/auth/login"         # opened in the browser
token      = "/auth/token"         # the one POST that turns the code into a sign-in
callback   = "/api/demo/callback"  # the way back on this PC; left out: "/cb"
token_body = "form"                # or "json": code and verifier
```

Login and exchange must be under the host's path in `net`, when it has one. The table without
`sign_in = true`, or beside `user_origin`, is refused. `sign_in` or `secrets` without the table
parses (the relay signs in at the user's address), but a private package like that is refused at the
review and at the start.

**The way through.**

1. The user presses **Connect** (`plugin_sign_in`). The plugin gets `sign_in` with 32 random bytes.
   Nothing else makes that event.
2. `sign_in_open {challenge}` counts once for a press, within 120 s. The host makes the state,
   listens on `127.0.0.1` at a random port and opens `https://<host><login>?port=..&state=..&challenge=..`.
   Without a press it is refused and counted (`sign_in:no_click`, `sign_in:click_too_old`).
3. The host takes one request at the declared path with the right state. It keeps the code; the
   plugin hears `sign_in_result`.
4. `http_post {route: "exchange", verifier}` goes out once. The verifier must fit the challenge; a
   wrong one uses the sign-in up. The host adds the code. Address check, day's cap and size caps are
   those of `http_send` (22.4.2). `refresh` is `refused`: the table names no path for it.
5. `secret_set` is taken only if the value stands in the 200 answer of this instance's exchange.
   What is refused is counted (`secrets:not_from_the_exchange`), at most 6 a minute are looked at.

**What the plugin sees:** the answer, so its token, because it must send it. Never the code, the
state, the port or the address.

**What is kept** is one keyring entry for each slot, name and host, named by a hash
(`plugin-secret-<32 hex digits>`). There is no file in its place. `plugins/secrets/<slot>.json`
lists those hashes, so that every entry can be found again and deleted; it says nothing of a host.
`start.secrets.token` is there only with `secrets`, for the host the table names and `net` still
covers. A new version that signs in elsewhere gets nothing, and the old entry is deleted.

**Disconnect** (`plugin_sign_out`) is the app's. It works with the plugin off, blocked or failed,
ends a sign-in that is under way, and starts a running plugin afresh (`stop sign_in_change`).
Uninstall and key removal delete the entries too, also when the saved data stays. Each does all of
its steps, also after one failed, and says what failed. A keyring that does not delete is said in
an error. The list of hashes then has a mark, written before the first deletion: until a new
sign-in is kept, the plugin gets nothing, also after a restart, and each start of it tries the
deletion again.

`plugins_list` says `signed_in`, never of whom or where, and `sign_in_phase`: `none`, `waiting`,
`refused` or `failed` (over 150 s in one step counts as that). It is the host's own view, and a new
list goes to the windows when either changes, or when the first value is saved. A browser that does not open is told to the
plugin as `listen`: api `"1"` has no code of its own for it.

The two services (`services/signin.rs`, `services/secrets.rs`) know nothing of private plugins; the
relay adapter (S9c) can use them with its own address.

#### 22.15.9 Open (recommended answer first)

1. **StarOrg can block a key id:** yes, after the first use. The list is read whole and compared on
   the PC, so nothing is sent; the 7-day rule would then hold for private plugins with a way out.
2. **Bytes a day:** 16 MiB until a real use is measured.
3. **The process look on Windows:** what it costs every 5 s is not measured on a real PC.

#### 22.15.10 Tests

| Test | Shows |
|---|---|
| `private_keys_round_trip`, `a_changed_key_file_counts_as_no_keys`, `an_older_key_file_is_refused` | the file, its MAC and its counter |
| `an_id_is_pinned_to_its_first_key`, `a_reserved_or_compiled_in_id_is_refused`, `the_updater_key_and_slot_keys_cannot_be_added`, `every_id_of_this_app_is_reserved` | whose id it is |
| `floor_survives_uninstall_and_key_removal`, `lower_version_is_refused_same_version_is_reviewed` | no way back to an older version |
| `private_maximum_table`, `raw_is_never_private`, `no_user_origin_shared_team_in_private`, `net_count_and_shared_host_rules` | each key: allowed, above, never |
| `private_install_needs_key_and_dialog` | in the host and through the app's commands |
| `the_makers_key_may_be_a_third_entry`, `a_new_makers_file_installs_after_one_yes`, `a_file_with_its_makers_key_installs_after_one_yes`, `a_failed_install_leaves_no_key`, `a_key_in_a_file_is_held_to_every_rule`, `a_key_added_meanwhile_ends_the_review` | **(12-31)** a new maker's file |
| `private_plugins_do_not_need_developer_tools`, `removing_a_key_uninstalls_what_it_signed` | |
| `no_request_names_a_private_slot`, `a_private_slot_is_never_listed_or_held` | the official list has no say and hears nothing |
| `private_id_is_in_no_output` | lists, `Debug`, errors, audit, Activity, the report, file names; `nothing_that_sends_names_the_plugin_values` for the code that serves or sends |
| `two_private_plugins_share_nothing`, `a_freed_slot_hands_nothing_to_the_next_plugin` | |
| `an_id_is_pinned_to_the_whole_key`, `a_row_nobody_vouches_for_can_be_overruled`, `a_false_row_of_a_damaged_key_list_can_be_overruled`, `data_without_an_owner_is_not_promised_back` | twin key ids, and starting anew |
| `a_keyring_that_waits_for_the_user_holds_nobody_up`, `a_keyring_that_waits_for_the_user_holds_up_no_other_plugin`, `try_again_asks_the_keyring_and_starts_what_waits` | the keyring's prompt |
| `a_key_goes_also_when_the_installed_list_does_not_read`, `a_removal_does_every_step`, `a_sign_out_outlasts_a_restart` | what is taken away is gone |
| `the_section_shows_before_anything_is_installed`, `an_empty_slot_uses_nothing`, `without_listed_slots_the_stop_list_is_not_read` | 22.15.5 |
| `the_window_is_told_what_only_the_page_shows`, `the_page_is_told_how_a_sign_in_ends` | the page follows by itself |
| `private_slots_fit_the_totals`, `private_is_off_in_the_store_build` | |
| `sign_in_only_by_the_users_click`, `connect_opens_the_browser_and_nothing_else_does` | 22.15.8, step 1 and 2; the second over the real engine |
| `sign_in_goes_only_to_a_granted_host`, `callback_takes_only_the_declared_path_and_state` | |
| `exchange_is_once_and_checks_the_verifier`, `exchange_body_form_and_json` | |
| `secret_set_only_from_the_exchange_answer`, `secrets_are_per_slot_and_host`, `no_secret_in_debug_or_audit` | |
| `sign_out_works_with_the_plugin_stopped`, `disconnect_deletes_the_sign_in_whatever_the_plugin_does`, `uninstall_and_key_removal_delete_secrets` | with a keyring that refuses, too |
| `a_sign_in_without_a_host_is_not_installed`, `a_named_sign_in_is_said_with_its_host` | the review |
| `private_content_values_and_options`, `a_private_package_brings_content_values_and_options`, `a_private_package_of_content_alone`, `ids_of_private_content_and_values_are_the_plugins_own`, `options_of_a_private_plugin`, `overlay_templates_of_an_official_plugin`, `a_value_says_how_long_it_counts`, `age_goes_on_asleep_and_never_back`, `a_private_package_brings_content_values_and_options` (names a document may not have); `designerpackitems.test.ts`, `designerpluginvalues.test.ts`, `designerpicture.test.ts` | 22.15.12 |
| `game_stop_is_told_once`, `start_says_whether_the_game_runs`, `an_option_change_restarts_with_the_new_value`, `options_hold_only_declared_keys` | 22.15.6 |

#### 22.15.11 The page, the tools and the sample

**The page** (Settings > Add-ons > Plugins). Every word on it is the app's own.

- `PrivatePlugins.svelte`: Install from a file, the rows of what is installed, and, folded, **Makers
  you trust** with the form that adds one by hand. It is there when a private row is, or a key to
  take away (22.15.5). A
  name for a key has 40 characters, there as in the host. The form refuses the
  private half of a key before it is sent to the backend.
- `PluginReviewDialog.svelte`: the boxed standing, the louder line of the picked log level, one line
  for each grant ("New" at an update), the buttons of widgets with their real actions, the own id,
  the key and the first 12 digits of the hash, as the system's dialog shows them. No log level is
  picked for the user. Closing it is `plugin_review_cancel`.
- `PackagePluginPage.svelte`: the page of any sandboxed plugin, the same with the switch off.
  `lib/pluginPackages.ts` says for each state code what the user can do; a test holds its codes to
  `PackageState::code`. The sign-in's text is `sign_in_phase`; the page has no clock of its own. It
  reads the list again when it opens and before Uninstall asks. "What it may do" reads the installed package's grants, not the row's.
- `PackageNotices.svelte`: Repair and Remove all. `SavedDialog.svelte`: keep or delete, with neither
  picked. `KeptData.svelte`: the data of removed plugins.
- A "Cancel" in a system dialog (`cancelled`) is said as "Nothing was changed", never as an error.
- Mock: `&plugins=private&private=<scenario>` (`mock-private-plugins.ts`), rendered in every state
  by `app/scripts/render-private-plugins.cjs`.

**The tools** ([the guide](../../private-plugins.md)). `scripts/private-plugin.mjs` makes a key,
packs and signs a folder into `<id>-<version>.starorg` with the `.pub` in it, and checks either kind. Keys and signatures come from the Tauri CLI that signs
the app's releases; its `.pub` file is the key text once more in base64, which `PublicKeyLine::parse`
takes. Packing and checking is `app/src-tauri/examples/private-plugin.rs`: the app's own
`read_bundle`, `read_private_package`, `private::LIMITS` and `Module::load_capped`, with no network,
no keyring and no settings.

**The sample**, `examples/private-plugin`: WebAssembly text with `log = "events"` and 4 KiB of
storage. It counts what happens in the game and shows the count as a live value (`events`) in its own
widget. It brings one theme, one widget, one screen, one overlay template and one option (22.15.12),
takes two links and has one button (22.16).

| Test | Shows |
|---|---|
| `the_sample_plugin_installs_and_counts` | key, review, install, switch, option, events of a real log reader, storage across a restart |
| `the_packed_sample_installs_and_counts` (needs `STARORG_SAMPLE_ZIP`, `STARORG_SAMPLE_NEWER`, `STARORG_SAMPLE_PUB`) | the same for a zip of the packer, so for a signature of the Tauri CLI |
| `app/tests/pluginpackages.test.ts` | words for every state and grant, the groups, the mock |

#### 22.15.12 Content, live values and options (amendment of 2026-12-30, second)

The owner: a private plugin must be able to bring widgets, themes and templates for screens and
overlays, and widgets that show the plugin's own data.

- **Content** is 22.10 unchanged, with a fourth kind for every sandboxed plugin: `overlays`. The
  document is an overlay's share file with its own panels and look inside. It is read by the same
  importer with `keepDangerous: false`, listed in the overlay designer under "Plugin: <name>", and used
  only as a copy. Nothing serves a plugin's document to a stream or the game overlay: both read the
  player's own designs. A package of content alone has no code, for private plugins too.
- **Ids of a private package** (documents, values) are made from its own id, not from its slot: they
  are the same in the other slot and after a reinstall, and two plugins cannot have the same. The own
  id itself is in none of them.
- **Its values** have the slug `p` + 16 hex digits of SHA-256 over the own id. An author cannot know
  that easily, so a document says `plugin.self.<name>`, and the host writes the real name while it
  hands the document out. `self` is no slug. This holds for official packages as well.
- **One text of a document.** The review and the designer read the same text, with the real names in
  it (`ContentItem::text`, the only way from a package to a reader): a name that fits in one text and
  is too long in the other would make a part drop out and a button under it show. The package reader
  refuses a document in which any string, a key too, starts with `plugin.` and is not
  `plugin.self.<name>` with a declared name, or is written with an escape (`content::check_values`).
- **`stale_after`** (1 to 86400 s, optional, api `"1"`): older than that, a value is not in the
  answer, and the window is told so. Time counts while the PC sleeps, and setting the clock back
  makes no value younger; setting it forward makes one too old early.
- **In words.** Off, stopped or held: "Plugin is off". Too old: "Value is too old". These two replace
  the N/A of 22.11. The rest stays: "Not shown here", "Plugin not installed", no data yet.
- **Options.** A private manifest may have up to 8 `[settings.<key>]` of type `bool`, default `false`,
  with a label and a help text by the rule of a link's label (22.16.1). `enabled` and `sharing` are taken. They
  are beside Sharing, marked as the plugin's own words; `start.options` has them; a change restarts
  the plugin. An update keeps those with the same key, label and help. A new one, one whose words
  changed and one that is gone are switched off before the new code is there; if that cannot be
  written down, nothing is installed. An uninstall turns all off. A package without code has none. A private package's option is never "experimental"
  or a choice.
- **Mock:** `&plugins=private&private=content` with the sample's files put in by
  `app/scripts/render-plugin-content.cjs`, which renders and checks the page, the review and the lists.
- **The review** has a line for each: how many of each kind of content, how many values, how many
  options. It lists every option in its maker's words, as new, changed, as before or going away, and
  a row for every item, themes and those that go away too. Under a new or changed widget, screen or
  template it says what every button does, what a part that is a key by itself does (emotes, alert
  sounds, map, call for help, page keys: `PART_DOES` has a decision for every kind of part), the
  app's own panels it places with their buttons, and how many parts only a newer app can read. "No
  buttons." is there only when there is none of these.
- **Pictures for an assistant** (`design_picture`) have no plugin's values and none of its words.

| Threat | What stands against it |
|---|---|
| A template's button does something dangerous under a harmless label | Taken out by the importer, also in `press` of an indicator, on tap and on hold; the review lists what each button really does; the gate asks again at the press |
| A document reads otherwise in the review than in the designer, and a button shows only later | One text for both; undeclared, foreign and escaped value names refuse the package. A part for a newer app is counted in the review. **Not covered:** what it does after an update of the app |
| An update gives a switch that is on another meaning | It is off again, and the review says so |
| A template goes on air by itself | Only the player's own designs are served; a template must be copied first |
| A value carries a player's name to a stream, a phone or another program | A plugin's values are in one answer only, for this PC's own windows (`nothing_that_sends_names_the_plugin_values`, `plugin_values_are_on_no_bus_and_in_no_other_answer`). **Not covered:** the user captures the app's own window |
| A value passes as a reading of the game, or acts | 22.11: its own names, "from Private plugin 1" on the panel, refused in every rule |
| An old or missing number is taken as true | The four texts above; never 0 and never the last value |
| A text value or a name hides or forges something | Cleaned and cut by the packs' rule, drawn as text; no markup |
| An item takes the id of a built-in, a pack, another plugin or the player's | Ids are the host's; a taken one is left out there and refused again in the designer; the player's own wins |
| An option's label talks the user into something, or looks like the app's words | The signs of a link's label only (22.16.1), in quotes and in a direction of its own in the review. Under "The plugin's own switches. The words are its maker's."; it gives the plugin no grant |
| The own id leaks through a shared design | A shared design has the hash only. **Not covered:** who guesses the id can check the guess |

### 22.16 Links into a plugin, and buttons on its page (2026-12-30)

A website or another program can hand something to a plugin, and a plugin's page can lead
somewhere. Both are declared in the manifest, and both do nothing without the user's press. For
every sandboxed plugin, published or private; built behind the feature `sandbox`.

#### 22.16.1 The manifest

```toml
[capabilities]
links = true
opens = true

[links.show]
label      = "Show the notes"
opens_page = true

[links.add_note]
label = "Add a note"
[links.add_note.params.note]
type       = "text"        # text, number, bool, choice
max_length = 80            # characters, 1 to 200
required   = true
[links.add_note.params.count]
type = "number"
min  = 0
max  = 99

[opens.manual]
label = "Read the manual"
url   = "https://docs.example.org/notes"

[opens.mining]
label  = "Where to mine"
screen = "mining"          # one of the screens of an open link
```

- At most 8 links with 8 parameters each, and 8 buttons. A name is a letter and then `a-z`, `0-9`
  and `_`, at most 24. A label is one line of at most 60 characters. It stands in quotes,
  so it has only letters and digits of any script, spaces, and `. , ' ( ) - / & : ! ? + %`: no
  quote or anything that looks like one (primes, modifier letters, `''`), no blank filler, no
  separate accent, and at least one letter or digit.
- The parameters keep the order they are written in. The question shows the values in it.
- `number` needs `min` and `max`. `choice` has 1 to 16 `choices` of letters, digits, `-` and `_`.
- A link with `opens_page = true` takes no parameter.
- An address is `https`, with a host by the rules of `net` and a plain path: no port, user, query,
  fragment or escape. No value of the plugin is ever put into it.
- A capability without a table, or a table without its capability, is refused.
- A package of cockpit content only (22.10) may have `opens`, which the app carries out itself, and no
  `links`, `values` or options: nothing in it could take, set or read one.
- **Ceiling.** A published plugin's row must have `links` or `opens` and name each address (or a
  path above it). A private plugin may have both; an address on a host where anybody can have a
  place needs a path.

#### 22.16.2 The link

```text
starorg-codex://plugin/<plugin id>/<link name>[?<name>=<value>[&...]]
```

`app/src-tauri/src/pluginlink.rs` reads the text as it was sent, before any URL parser repairs it.
One spelling is right: lower case, no port, user, fragment, trailing slash or escape in front of
the `?`; at most 2048 characters; every name once. Values are percent-encoded UTF-8, a space is
`+` or `%20`. Control, invisible and blank filler characters are refused, by the rules of the open
and ship list links. Then the declaration: a name it does not have, a missing required one, a
value of another type or outside its limits, and the link is dropped whole. A number is
`-12.5`: no plus, exponent or leading zero.

**The id is the package's own.** A published plugin's is its row's id. A private plugin is found by
the id inside its package, in the signed list of 22.15.2; `tools.starorg.private1` is no plugin's
id and finds nothing. An own id cannot begin with `tools.starorg.` or be one of the app's
(22.15.2), and one id is in one row, so no link can reach a plugin under another's name. With
no private plugin installed the list is not read, so a link shows no
prompt of the password store then.

#### 22.16.3 What happens

1. The link is counted: 6 a minute and 15 in 10 minutes, whoever they are for. One more does nothing
   at all, and Activity says so once.
2. A link that does not read (22.16.2, before the declaration) is dropped with a line in Activity.
   Then the window comes forward. Both are before anything about a plugin is looked up.
3. On another thread the plugin is looked for and the link checked. One question waits at a time,
   10 minutes at most; a link that comes meanwhile is dropped and never takes its place.
4. The window shows one of these:

| Found | Shown |
|---|---|
| The plugin runs, was given `links`, and the link is right | the question: the app's name of the plugin, the label in quotes, how many values there are, and each as plain text in the manifest's order. For a private plugin its own id too, because the app calls it "Private plugin 1". **Cancel** has the focus |
| The plugin is off or may not run | that it is, and that nothing was done. **Show it in Plugins** is a press of the user's |
| Anything else | one quiet line, the same for all: "A plugin link was ignored" |

   The box scrolls as a whole, from the first line on, with the buttons after the last value. The
   button that says yes takes no press until the window was in front for 0.7 s: coming to the front,
   showing again, and every press before that start the time anew.
5. After a yes everything is checked once more: switched on, may run, still given `links`, and the
   same file as when it was asked. While that goes on the question keeps its place: no other link
   takes it, and it is not shown or answered again. It goes when the yes worked, and stays with the
   reason when it did not. The window ties an answer and its error to the question's number. Then
   the plugin gets one event:

```json
{"v":1,"t":"link","now_ms":0,"mono_ms":0,"name":"add_note","values":{"count":2.0,"note":"text"}}
```

Never the text of the link, and nothing of a refused or declined one. A parameter that was left out
is absent.

**`opens_page` links** show the plugin's page, and the plugin is not told. So "Always allow this
link", which only these offer, can never make a plugin do something without a question. It is kept
in `<data>/plugins/links.json` with the SHA-256 of the package the question was about, and refused when another one is
installed by then: an update or an
uninstall takes it back, and so does **Ask me again** on the plugin's page.

A link never installs, updates, switches on or signs in a plugin, changes a setting, starts sharing
or sends a game action.

**Activity** has the app's name of the plugin and the link's name once that is a declared one,
never a value, and nothing out of the text of a refused link. These lines begin with "Plugin link: "
or "Plugin button: ", and the diagnostics report has only that beginning of each.

**The plugin's queue** counts the text of a link's name and values like every other text.

#### 22.16.4 Buttons

A plugin's page shows a button for each `[opens]` table, with the address or the screen beside it.
The press goes to the app with the names of the plugin and the button and the SHA-256 of the package
the page was drawn from. When another package is installed by then, nothing is opened and the page
shows the new buttons. Else the app takes the address from the checked package and opens it in the system's browser. A plugin has no action for this. A
plugin that may not run has no buttons.

**In widgets: not built.** A cockpit panel is drawn from a closed list of elements, none of which
can be pressed to open something, so it needs a new kind. What that takes: an element `open` whose
only own field is the name of an `[opens]` table of the same package; the host shown in the element
by the app, not by the package; pressing it only in the app's own window, never on a LAN device,
the stream overlay or the game overlay, where it is drawn as plain text; a check in the package
reader that the name is declared; and the same command as the page's button.

#### 22.16.5 Review

One line for each link and button, in the app's words, with the label in quotes (in a text direction of its
own, U+2068 to U+2069) and the address in full. A link's line has each parameter with its type,
limits or choices, and whether it may be left out. In an update a line is marked as new when its link or button was not in the old package in
exactly this form: a new name, another label, parameter, limit, host, path or screen.

#### 22.16.6 Threats

| Threat | What stands against it |
|---|---|
| A website makes a plugin do something | The question each time, with every value and their number, the buttons below the last one; Cancel has the focus; no "always" for a link the plugin hears of |
| A website finds out whether a plugin is installed | The window comes forward for every counted link that reads, before the plugin is looked for, in every build. No answer goes back to the browser. **Not covered:** whether StarOrg Codex itself is installed, which any link of an app shows |
| A flood of questions, or one that swaps under the pointer | One at a time, also while an answer is carried out; 6 links a minute and 15 in 10 minutes; no replacing; 0.7 s in front before a yes counts |
| Long or many values push one out of sight | The manifest's order, not the link's; no list that scrolls by itself |
| A link is read differently by two parsers | The text as sent is read by one strict reader; the URL parser's form is not used |
| A value looks like the app's words, or hides something | Control, invisible and blank filler characters are refused; values stand apart from the text, as text only, each in its own direction |
| A label says something false ("Update StarOrg Codex") | In quotes, after "The plugin calls this link"; only letters, digits and a few signs, isolated from the text around it. **Not covered:** a label can still lie, which is why the plugin is named first |
| An id poses as another plugin's | 22.16.2 |
| An update changes what a link or a button does | The question, "always" and a press on a button hold for one file; the review marks the change and says what the link takes |
| A plugin sends the user to a bad site, or data out through an address | A fixed address from the signed package, shown in the review and beside the button; only a press opens it; no value goes into it |
| The link's text ends up in a log | Only counts, the app's name and declared names are written; the diagnostics report leaves the names out |

#### 22.16.7 Tests

| Test | Shows |
|---|---|
| `links_and_what_they_carry`, `a_link_table_outside_the_rules_is_refused`, `an_open_is_a_fixed_https_address_or_a_screen`, `links_and_opens_have_a_ceiling`, `parameters_keep_the_order_they_are_written_in`, `a_label_is_made_of_letters_digits_and_a_few_signs` | the manifest and its ceilings |
| `links_and_buttons_are_said_and_asked_again_when_they_change`, `an_update_marks_each_kind_by_itself` (beside values, content and options) | the review |
| `only_one_spelling_is_a_plugin_link`, `a_link_is_held_to_its_declaration`, `a_link_gives_checked_values` | hostile links |
| `nothing_goes_to_the_plugin_before_the_yes`, `one_question_at_a_time_for_ten_minutes`, `a_plugin_changed_since_the_question_gets_nothing`, `six_a_minute_are_looked_at`, `fifteen_in_ten_minutes_are_looked_at`, `an_answer_being_carried_out_keeps_its_place`, `always_is_not_saved_for_another_copy`, `the_diagnostics_report_has_no_name_of_a_link`, `the_lines_say_nothing_of_the_link` | the question |
| `a_plugin_link_is_one_arrival_and_leaves_one_quiet_line`, `a_plugin_link_is_read_as_it_was_sent` | the way through the app, in a build without sandboxed plugins too |
| `a_link_reaches_the_running_plugin_after_the_yes`, `no_link_finds_a_plugin_by_another_id`, `always_allow_ends_with_the_copy_it_was_said_for`, `a_button_opens_its_fixed_address_or_screen` | over the real store and engine |
| `event_without_its_grant_is_never_sent`, `a_queue_of_big_heads_is_full_by_size`, the fixtures `link*.json` | the event |
| `a_package_of_content_runs_nothing` | buttons without code |
| `app/tests/pluginlinks.test.ts` | the example link, the watcher, the answer by number, the 0.7 s, the mock |
| `app/scripts/render-private-plugins.cjs link` | the box with eight long values, and when a yes counts |

#### 22.16.8 Open (recommended answer first)

1. **A link the plugin hears of is asked about each time.** "Always" for one of those would need a
   list of what it may carry; not before somebody needs it.
2. **`opens_page` links take no parameter and are not told to the plugin.** A page that opens at a
   place of its own would need both.

### 22.17 As built: the relay in its slot (S9c, S10r, S11 to S14, S18, S19, 2026-12-30)

Where this and a row of section 17 or 22.7 differ, this is what the code does.

- **Files.** `app/src-tauri/src/plugins/sandbox/relay/` (`service.rs` what the plugin may ask,
  `link.rs` the connection as the host wants it, `auth.rs`, `store.rs`) and
  `app/src-tauri/src/relay/slot.rs`. There is no `plugins/relay_slot/`: the relay host and its
  session (`relay.rs`, `relay/session.rs`) are used in both builds, with a port to the plugin in
  place of the publisher. So **S16 removes the built-in parts of `relay.rs`, not the file**.
- **S18a and S18b.** 149 old tests. 119 of them run unchanged and under their own names on the
  slot's host in a `relay-plugin` build. The other 30, 11 about the app's own renewals and 19 about the
  built-in row, have new tests. The table is `plugins/sandbox/relay/ported.rs`; two tests there
  hold it against the files.
- **S13.** `plugins/sandbox/relay/real_tests.rs`, eight ignored tests with the real package in the
  real engine and slot against a relay on 127.0.0.1, and one for a signed bundle:
  sign-in, hello and welcome, frames, Stop sharing, a full room with squads, seeing the team alone,
  the leave clock and Reconnect, 4409, renewals, the relay gone and back, every stop, a stuffed
  `snap`, a call for help. **Result (Linux, 2026-12-30): all
  pass**, but the full room needs a PC that is not overloaded (section 7, the deadline). Package
  `tools.starorg.relay-2.0.0.scplugin`, 515 319 bytes, SHA-256
  `8a442483fd8a174e877eee11e2006791e2f07460dd4551695c3d8231de6bc0ed` (after the review). A `snap` of 4 003 408 bytes
  was the drawn team after 0.49 to 0.65 s in a debug build, the socket and the rebuild included.
  The tests write the app's own version into `min_app` while the app is below 2.3.0, and nothing
  else. The eight also pass as a Windows program under Wine (0.75 s for that `snap`).
  **Not done:** a real Windows PC, a relay other than the test's, the package that will be
  published.
- **A package made on this PC** (feature `local-package`) was signed with a key made for one run,
  put into a bundle, and installed through the review and its question
  (`a_signed_bundle_through_the_dialog`; the file dialog itself is a stand-in). A slot with
  another key refused it.
- **A bug older than the slot, found by its tests:** a save of the settings in the moment after a
  `welcome` wrote back a file without the room's id, and the connection started again once.
  `save_settings` now keeps the id of the same address and room, in both builds. The table in
  `ported.rs` counts its test, so it says 17 for `tests_session.rs`.
- **The count of a team** leaves out who just left, though the row stays for 60 s (section 10).
- **Until S15** the row has no key and the index no repository, so a normal `relay-plugin` build
  installs nothing.
- **After the review of the slot (2026-12-31):**
  - A launch that finds the gate closed (switch off, held, blocked, not installed) is settled
    there: sharing, See my team and `resume` go. So does `resume` when the switch goes off.
    Turning the plugin on is never a Start sharing. The price: a stop list that was too old at
    the start and is read seconds later brings no "Reconnect?" in that run.
  - `Side::consent_ended` can fail. An update, and an install after a removal, is refused when
    `config.toml` cannot be written; a block and a removal go on. Consent is **not** bound to a
    package hash: every way to other code passes that one place, and a changed file never runs.
  - A join link that turns the plugin on is read first and saved while the gate is still closed
    (`RelayHost::join_before_on`): See my team goes off when it names another room. A link that
    does not read leaves the plugin off.
  - Removing every secret goes on after a failure and tells the first one. The remove question
    says that the sign-in and the room password always go.
  - In the plugin: the team is put together at most four times a second, however many messages
    come. 480 small messages a second into a full room take 0.31 to 0.36 s of the 2 s in 10 s
    (`a_flood_of_small_messages_is_measured`, release build). A renewed sign-in that ends no
    later keeps the connection and is not renewed again. Everything of S13 passed again on Linux
    with that package; under Wine it was not run again.
- **Joined with the private plugins, the content and the links (2026-12-31):**
  - Closes 4402 (`NEW_GRANT`) and 4410 (`ROOM_ENDED`) are final like 4409, in the plugin, in the
    host's lock and in the built-in relay, each with the host's fixed words: "The relay needs a new
    permission for this room. Ask who runs it." and "The room has ended.".
  - One way to install, review, update and remove for the official relay and for private plugins:
    `PluginReviewDialog.svelte`, `PackagePluginPage.svelte` and the `pluginPackages` store. The
    relay adds its own lines: an update ends sharing, the app asks GitHub for the stop list, and the
    sign-in and the room password always go with the plugin.
  - `Side::consent_ended` is called before **every** install, a first one and a private one too: a
    lost or damaged `installed.toml` must not hide a consent that stands. A plugin without such a
    consent answers yes.
  - The relay's row may use 32 MiB of memory, not 64: the package asks for no more than the default
    16 MiB, and with the two private rows the table has to stay in 256 MiB (22.15.1).
  - The relay's switch on a display: with the plugin not installed, off or held it reads as off
    with the reason and starts nothing. Off works in every one of these, ends sharing and what
    would reconnect, and keeps the sign-in.
