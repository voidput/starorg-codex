---
title: "Plugin sandbox (2.3): WebAssembly plugins, first for the relay"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Plugin sandbox (2.3): WebAssembly plugins, first for the relay

Phase P5 ("tier 3") of [the 2.x framework](v2-plugin-framework.md), cut down to what carries
**one** plugin in 2.3: the telemetry relay, which leaves the app and is installed from GitHub
([relay plugin](relay-plugin.md)). Nothing here is built yet.

Owner's decisions (2026-12-25, final): the relay is no built-in plugin in 2.3; the sandbox is
built first and the relay is put on it; development is in a private repository with a public
mirror the app installs from; the party, fleet, called target and need-help panels stay in the
app and stay empty until the plugin is installed; all relay networking, sign-in and sharing code
leaves the app (how far a sandbox can meet that is in section 18 and Open 1). Standing: the owner
ships the relay while section 5 of the game maker's developer terms is unresolved, and must be able to turn it off, also for people who already installed it.

**How to read the evidence.** "Checked" means read in this worktree on 2026-12-25 (file and line
given). "Research" means measured or looked up by the research pass of the same day and **not
repeated here**: versions, sizes, timings, licences, advisories, Store policy text and GitHub
behaviour are all research unless a file and line is given. Numbers marked "proposal" are choices
of this spec, not measured.

Reviewed on 2026-12-25 (security, and fit with the code); the findings are worked in.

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
| A plugin context offers signals, a publisher, dependency state, report, log, bool options and a key-value store. No network, secret, timer, browser, status or team call | `crates/starorg-plugin-api/src/plugin.rs:66-86` |
| `register_builtin` is the only way into the registry; the reserved prefix `tools.starorg.` is refused for any other origin | `crates/starorg-plugin-host/src/registry.rs:16`, `:153`, `:221` |
| `net-user-address` is a built-in-only capability | `crates/starorg-plugin-api/src/manifest.rs` (`Trusted::NetUserAddress`); `app/src-tauri/src/plugins/relay/plugin.toml:19-25` |
| Settings parse as bool, int, string, enum and port; the comment says the form renderer comes later | `manifest.rs:316-368` |
| The availability reasons are `NotInThisBuild`, `StoreBuild`, `Platform`, `Provider`. Availability is read **once per process**; `readiness()` is asked again on every pass, and `Blocked(Reason)` there stops a running plugin and shows as `Waiting` with that reason | `crates/starorg-plugin-api/src/state.rs:56-70`; `plugin.rs:26-39`; `crates/starorg-plugin-host/src/reconcile.rs:193-199`, `:235-300` |
| The app can ask for a pass when a plugin's conditions change | `Host::refresh`, `Host::nudger` (`crates/starorg-plugin-host/src/host.rs:498-512`) |
| A changed relay, room, name in the room or room password, a group turned off and See my team turned off already stop the publisher before the save waits | `moves_or_narrows`, `app/src-tauri/src/relay.rs:934-960` |
| The relay crate links Tokio `net`, a WebSocket client on the OS TLS stack, a blocking HTTPS client and OS random numbers | `crates/starorg-relay/Cargo.toml`, `[dependencies]` |
| The relay's timings and size caps | `crates/starorg-relay/src/publisher.rs:50-77` |
| A live stream hands the relay the **raw** frame today | `app/src-tauri/src/telemetry.rs:117-131` (`RelayFeed::Frame`) |
| `team.rs` takes its clock from Tokio | `crates/starorg-relay/src/team.rs:24` |
| Toolchain 1.99.0; declared `rust-version = "1.94"`; `unsafe_code = "forbid"` | `rust-toolchain.toml`; `Cargo.toml:10`, `:77` |
| `minisign-verify` 0.3.0 and `zip` 9.10.0 are already in the lock file (through the updater), neither as a direct dependency; no WebAssembly engine is | `Cargo.lock:2690`, `:7224`; `app/src-tauri/Cargo.toml:107` |
| Patch repos: 6 h check, 30 min retry, pinned numeric repo id, no redirect followed, a path list of `patch-repo.toml` and `patches/<stem>` | `crates/starorg-core/src/source/patch_repo.rs:59-76`, `:397`; `crates/starorg-net/src/patch_repos.rs:76`, `:169` |
| The built-in count is pinned at 8 by a test | `app/src-tauri/src/plugins/mod.rs:254` |

Research, not repeated here (the claims this design depends on most)

- wasmi 2.0.6 (MIT/Apache-2.0, minimum Rust 1.86) passes this repository's `deny.toml` with no
  new exception; it added about 1.6 MB to a stripped Linux binary and 7 new crate names.
- A 17 KB JSON frame took about 1.2 ms per call in wasmi; plugin work here is one call a second.
- An endless loop was stopped at a 250 ms limit by fuel slices plus a clock check; a 64 MiB memory
  cap held; a looping start function, a 4 GiB memory, a huge table and endless recursion were
  refused or stopped with the host alive.
- wasmi charges fuel for lazy translation: one 6 MB function asked for 42 million fuel at once.
- wasmi has no component model, one main maintainer, no stated support period, and 2.0.0 to
  2.0.2 are yanked.
- The relay's pure files (address, filter, groups, link, secret, protocol, team) pass `cargo
  check` for `wasm32-unknown-unknown` with one line changed; the full crate does not.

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
- One call at a time, one thread per plugin, a fresh instance for every start. Nothing but the
  stored token survives a stop, and the host accepts only a token the relay just issued (below).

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
| `start` | always | `mode`, `settings`, the plugin's secrets for the current address, 32 random bytes, app version and api |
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
| `ws_open` | `user_origin` with `ws` | no argument: the host uses the saved address and the path `/ws`; refused in mode `idle`; held back until the reconnect floor (section 7) |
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
click. The door (room password or invite) is written by the host only. The callback's `code` is
checked by the host: 1 to 512 characters (p) of `A-Za-z0-9-._~`.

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
2. `frames`, `publish` and `trusted` stay refused for anything not compiled in (threat model
   enforcement point 5). `shared` is a different capability from `frames = ["raw"]` on purpose:
   no grant reaches the raw frame.
3. **Grant at install.** The install dialog lists the capabilities in plain words (what data,
   to which address, that the relay's operator and the room can read it) and is the grant.
   `installed.toml` stores id, version, SHA-256 and the granted list (threat model R11). A new
   version starts with nothing until the user approves it (section 13).
4. A grant is not consent to share. The chain stays: install, plugin switch on, address and room,
   sign-in, groups, **Start sharing**. Each is the user's own step in host UI.
5. Audit list: grants, denials, traps and budget overruns, as ids and counts. Never a value,
   an address or a host name in diagnostics (threat model Open 9).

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
- The registry stays sealed at start with the same ids in every build, the count stays 8, and the
  id the window and the saved settings refer to does not change.
- Threat model R10 holds as written for the registry. The addition is: a **package** may carry a
  `tools.starorg.` id only when it is signed by a compiled-in key and a slot with that id exists.
- A general loader (`Registry::register_loaded`, ids not known at build time) is the later step.
  It reuses the runner, the package reader and the services unchanged.

## 6. Conflicts with the older rules, and how each is settled

| Conflict | Settled as |
|---|---|
| R16 refuses loopback and private targets for sandboxed plugins; relays run at home and on this PC, and today's address rules accept them (`crates/starorg-relay/src/addr.rs`) | R16 stays for manifest-named `net` hosts. `user_origin` is another capability with another shape: the user types the address into a host field; the plugin cannot name a host, a port, a path, a method, a header or a body; the only requests are a WebSocket upgrade on `/ws` and a POST to two fixed paths. T5's attack (reading `/api/snapshot`, posting `/api/trigger`) needs a GET or a free path, which do not exist. Added: loopback, private and link-local targets need one extra confirm in host UI, the app's own ports (bridge, MCP, LAN view, overlay, the game's port) are refused, and both are checked on **every** connection (section 9) |
| `net` takes exact DNS names; the relay needs the user's address | `user_origin` (above). `net-user-address` stays built-in only and loses its last user when the built-in relay is deleted |
| The reserved id | The slot (section 5) |
| `shared` hands data to code the user installed; the old answer to Start sharing was given to compiled-in code | Sharing does not carry over: consent version 3 ([relay plugin](relay-plugin.md), migration) |
| Team data: "the host keeps no copy" ([party and fleet](relay-party-fleet.md) section 8) | Cannot hold in a sandbox: the validated team must live in the host to be drawn. See section 18 |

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
| Inbound WebSocket message | 1 MiB while sending only, 4 MiB while receiving (`publisher.rs:68-71`) |
| WebSocket timeouts | connect 15 s, send 10 s, ping after 45 s idle (`publisher.rs:54-63`) |
| Reconnect | the host holds a `ws_open` back: 1 s after the last connection ended, doubling to 30 s (today's `BACKOFF_MIN` and `BACKOFF_MAX`, `publisher.rs:56-57`), back to 1 s after a connection that lasted 60 s (p) or a user's own action |
| `http_post` | 20 s, 64 KiB answer, no redirect, at most 6 a minute (p); the request holds only what section 4 lists |
| Secret | the token at most 4096 bytes; 6 writes or deletes a minute (p) |
| `sign_in_open` | one per `sign_in` event |
| `status`, `team` | 4 a second each; a `team` message at most 16 KiB (p) |
| Timers | 8 slots, 50 ms to 15 min |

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
   and is unchanged from today.
8. The preview in the window shows exactly what the host hands over.

Catalogue signals are not a substitute in 2.3: values are missing or renamed, location would need
an identity grant, and the host would stop enforcing the user's groups (research).

## 9. Network and secrets through the host

A guest has no sockets. A new crate, `starorg-plugin-net`, holds the WebSocket client, the POST
client, the loopback callback and the address check. Its dependencies are the ones
`starorg-relay` has today (Tokio, `tokio-tungstenite` with the OS TLS stack, `ureq`), so no new
third-party crate comes in.

- **Address**: the host's field, parsed by today's rules (`wss`/`https` to any host, `ws`/`http`
  only to loopback), plus section 6. A changed address turns sharing and See my team off and
  starts a fresh instance that gets only the new address's secrets.
- **Every connection is checked** (threat model enforcement point 4), each WebSocket connect and
  each POST, not only the save: the host resolves the name, sorts every answer into public,
  private or link-local, and loopback, and connects to an address it checked, with the typed host
  name for TLS. If any answer is in a class the user has not confirmed for this address, nothing
  is connected and the page asks. Unspecified and multicast answers are refused. The port is
  compared with the app's own ports as they are at that moment. The hooks exist (a resolver for
  `ureq`; `client_async_tls_with_config` on an own TCP stream for the WebSocket); **not
  verified** by a build.
- **WebSocket**: one connection per plugin. The host owns it, so a stop closes it at once and no
  hello can go out after a stop: a `ws_send` after `stop` is dropped. The two-second wait for a
  hello on its way (`HELLO_WAIT`) is not needed any more.
- **POST**: same origin, two fixed paths, no redirect.
- **Sign-in**: only after the user's click. The host binds `127.0.0.1` on a random port, makes
  the state, opens the browser at the saved address, checks the state in constant time, serves
  the fixed answer pages and keeps the code. The plugin does PKCE (from host random bytes), asks
  for the exchange with its verifier and reads the answer.
- **Secrets**: stored by the host in the OS keyring under plugin id, name and current address
  (the door also under the room). Passwords and pasted tokens are typed into host fields. The
  plugin does see the token, because the relay's hello carries it; what limits that is that the
  plugin's only network target is the token's own relay. Hiding the token would need
  more relay-specific code in the host.
- **What the page shows of the sign-in** ("As `<name>`, expires ...", "Your sign-in is for
  another relay") is the host's: it reads the claims of the stored token for display only, as
  today (`ClientToken::claims`; `app/src-tauri/src/contract/relay.rs:124-143`), and knows the
  address the token is stored under. That parser stays in `starorg-share` with the check for a
  pasted token.
- **Remove saved sign-in** is a host action that works with the plugin missing, blocked or
  failed.

## 10. Typed team input

The plugin keeps the relay's room picture and hands the host a finished team (`team` action).
What a plugin sends is untrusted in the same way as what a teammate sends.

- The host does not deserialize into the type the window reads. It parses into an input type and
  **rebuilds** every value: at most 12 members out of a count of at most 64; fleet indexes unique
  and below the member count; name at most 32 bytes with hidden characters made visible; ship 48
  and place or system 64 characters; class 64 printable ASCII; target id from the allowed set;
  hull, shield, fuel, health and oxygen finite and 0 to 1 or absent; ages at most 86 400 s; help
  time left at most 300 s; an unknown enum value refuses the whole message.
- The host ages the team: time since arrival is added to every age and taken from the help time.
- The host empties the team at once, tells the window, and drops the instance on: Stop sharing,
  Sign out, the plugin off, See my team off, Live telemetry off, a changed address, the stream
  ending, app exit ([party and fleet](relay-party-fleet.md) section 14, `stops_empty_the_team`),
  and also on: a changed room, name in the room or room password, any group turned off, Remove
  saved sign-in, a trap or failure, a block, and removal. After Stop sharing with See my team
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
- With no plugin installed the four parts read "Needs the Telemetry relay plugin" instead of
  "Not in this version" (`app/src/lib/designer/team.ts:216`).

## 11. Host-rendered settings and status

No plugin draws anything. The window draws one generic plugin page from host facts.

- **Form from a schema**: address, room, name in the room; room password and pasted token (a
  write-only field with Remove); See my team; the six group switches with their field lists,
  which come from the host's filter table. The manifest schema needs additions for this (secret
  and address types, field dependencies, per-field errors, action buttons). **In 2.3 these are
  not added**: the slot's page is first-party UI over host-owned settings. The general form
  renderer waits for the second plugin.
- **First-party UI, in every version**: the Start sharing question, Stop sharing, the join-link
  dialog, the "sharing was on before the update" question, Never sent, the preview.
- **Dropped**: the five-step setup wizard. The one page opens at the first missing item.
- **Status**: a `status` action with a closed enum (off, connecting, waiting, connected,
  needs_sign_in, replaced, refused, unreachable), a closed reason code, a closed sign-in error
  code, the accepted member name and retry seconds. **No free text.** The words for every code
  are the host's; an unknown code refuses the action.
- **What the host knows itself it does not ask**: whether the socket is open, the messages sent
  on it, the room name and the sign-in come from the host. `connected` with no open socket reads
  as connecting.
- **The relay's own words** are taken from the socket, not from the plugin: for `refused` the page
  shows the close reason after the host's cleaning (control and hidden format characters out, 120
  characters; `clean_reason`, `publisher.rs:740-751`, moves to `starorg-share`), as text, marked
  "The relay says:". On the plugin's page only, never in the Plugins row, Activity or
  diagnostics.
- The member name passes the host's label rule (`display_label`,
  `crates/starorg-relay/src/lib.rs:76`) or is left out.
- **Try again** is a host button: a fresh instance.
- **Activity**: written by the host from fixed texts (socket open and close, close codes, sign-in
  results, settings changes), coalesced over 10 minutes as today.

## 12. Package and signature

- One file, `<id>-<version>.scplugin`: a zip with `plugin.toml`, `plugin.wasm`, `LICENSE`,
  `THIRD_PARTY_NOTICES.md` (new) and an optional `assets/icon.svg`. Limits as in
  [the repo structure](v2-plugin-repo-structure.md) section 4.
- A detached minisign signature, made with the updater's own tool (`tauri signer sign
  --app-version <version>`), checked in Rust with `minisign-verify`, which becomes a direct
  dependency. Checked on 2026-12-25 with CLI 2.12.4 and a throwaway key: the `.sig` is the
  minisign text wrapped once in base64, its algorithm is the prehashed `ED`, and the trusted
  comment has a tab-separated `version:` field.
- The reader: base64-decode, `Signature::decode`, `verify(data, &sig, false)`, and only then read
  `version:`. The last argument refuses legacy signatures; the app's updater passes `true`
  (`tauri-plugin-updater` 2.14.1, `src/updater.rs:1901-1907`), so its code is not copied.
  **Not verified**: a full round trip through `minisign-verify`; task S4 does it first.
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
removal (this tightens R8, which allows a lower version after a removal). There is no rollback: a
bad release is fixed by a higher version or by a block.

**Residual.** Someone who controls the index repository but no key can hide a new version, a new
block or a new statement. A fresh PC cannot tell an old statement from the newest one; it falls
back on `MIN_AT_BUILD`. They cannot lift a block a PC has seen or offer a version below the
minimum it has seen.

**Uninstall**: stops the plugin, closes its connection, empties the team, removes the package,
the grant and the plugin's secrets. The host-owned settings (address, room, name, groups) stay
unless the user ticks "also forget the relay address and room". Panels and designs that place the
four team parts stay and read "Needs the Telemetry relay plugin".

**On disk**: `<data>/plugins/installed.toml` and `<data>/plugins/packages/<id>/<version>/` as in
the repo structure, section 6. Debug builds only: a package in `<data>/plugins/dev/<id>/` loads
without index and signature and is labelled "unreviewed". A release build has no such path.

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
  app's own repository, opened on a click; Remove and Remove saved sign-in still work; the four
  panels go empty with the same line. There is no override. A dev package with a blocked id is
  refused too.
- A block is also compiled in: `BLOCKED_AT_BUILD` in the app, empty by default, so an app release
  can carry a stop for PCs that cannot reach GitHub.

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
| `every_restart_cause` | one case per line of "Restart instead of trust": old socket closed, instance dropped, team empty; group on and renewal do not restart |
| `http_route_is_closed`, `http_post_is_typed` | a route outside the enum, an extra field, a wrong verifier, an exchange with no sign-in or a second one, a refresh with no token: no request |
| `secret_names_are_closed`, `only_an_issued_token_is_kept` | a name other than `token` is refused, as is a value that was not in the last auth answer; another address's secret is never delivered |
| `challenge_and_code_grammar` | 42 or 44 characters, `&`, `%` or a line break: no browser opens; a bad callback code is refused |
| `no_plugin_no_relay` | with no package installed and a full 2.0 `[relay]` saved: no socket, no listener, no request, no keyring read |
| `flooding` | 10 000 `ws_send`, `status`, `team` and `timer_set` in one answer and across answers: caps hold, memory flat |
| `slow_flooding` | eight 50 ms timers that each work 200 ms fail the plugin by the 10 s budget; `ws_open` in a loop keeps the reconnect floor; `secret_set` in a loop stays at 6 a minute; a second `sign_in_open` for one click is refused |
| `address_checked_on_every_connection` | a resolver stub: public at the save, loopback later; one public and one private record; an app port changed after the save: nothing connects until confirmed, or it is refused |
| `three_overruns_fail_the_plugin` | `Failed`, socket closed, team empty |
| `stuffed_team` | 100 000 members, 1 MB names, NaN, control and bidi characters, unknown enum: caps hold or the message is refused; the serialised team contains none of the planted strings |
| `stuffed_status` | bidi, zero-width and control characters in the member name, free text, an unknown code, `connected` with no socket: none reaches the page; the close reason is cleaned and marked |
| `canary` | a synthetic handle and ship name placed in every raw-frame field never reach an event (the filter's `FORBIDDEN` pattern) |
| `nothing_is_logged` | with planted names in events, actions and the team: Activity, the log, the audit list and the diagnostics text contain none |
| `stops_empty_the_team` | the list of section 10, one case for every entry; the team event fired; a team not refreshed for 20 s is gone whatever the message says |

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
name. `starorg-cli` and `starorg-mcp` link none of it.

## 17. Phases and tasks

Three phases. **A** adds crates the running app does not call, with one exception: the pure rules
that move to `starorg-share` (S1, S6) are re-exported by `starorg-relay`, unchanged. Socket and
listener code is **copied** in phase A, not moved. **B** builds the slot behind a cargo feature that
is off, so the built-in relay is untouched and shipped builds do not change. **C** switches over
and deletes. After every task the workspace builds, the gates pass, and the built-in relay works
as it does today until S16.

Size: S up to a day, M two to three days, L a week.

| Id | Size | Phase | Depends on | What | Files | How it is checked |
|---|---|---|---|---|---|---|
| S1 | M | A | - | Split the pure rules out of `starorg-relay` into a new crate `starorg-share`: groups, filter, link, address, label rules, the invite half of `secret.rs`, the client-token shape and claims, `clean_reason`, the link scheme constant. `starorg-relay` re-exports them | `crates/starorg-share/`, `crates/starorg-relay/src/lib.rs`, the six per-crate edits | Every existing relay and app test passes unchanged; `cli-deps` |
| S2 | L | A | - | `starorg-plugin-wasm`: wasmi behind a trait, the rules of section 3, the four exports, limits of section 7. Raise nothing else | `crates/starorg-plugin-wasm/`, `Cargo.toml`, `deny.toml` if needed, `THIRD_PARTY_NOTICES.md` | The engine rows of the hostile-plugin table; `cargo deny`; installer size before and after written into this file |
| S3 | M | A | - | Event and action types with caps, strict parsing, the grammars of section 4, golden fixtures and a `SHA256SUMS` file over them | `crates/starorg-plugin-api/src/wasm.rs`, `fixtures/wasm-v1/` | Fixture round-trip test; one bad fixture per rule, with challenge, verifier, code and token among them; the sums match |
| S4 | M | A | - | Package reader, minisign check, `installed.toml`, version floor. First step: a fixture signed with the updater's tool passes the reader of section 12 | `crates/starorg-plugin-host/src/package.rs`, `installed.rs` | The package rows of the hostile-package table |
| S5 | M | A | S4 | Index and statement types, the sticky stop list and its evaluation in the core; the fetch and the one-redirect download in the net crate | `crates/starorg-core/src/source/plugin_index.rs`, `crates/starorg-net/src/plugin_index.rs` | The index, statement, redirect and block rows, against an in-test server |
| S6 | M | A | S1 | Validated team input: output types and text rules move from `team.rs` to `starorg-share`; the rebuilding parser; aging | `crates/starorg-share/src/team.rs` | `stuffed_team`; today's team tests still pass |
| S7 | L | A | S1 | `starorg-plugin-net`: WebSocket, POST, loopback callback, address class and own-port check on every connection, reconnect floor. Copied code; the original in `starorg-relay` stays as it is and goes in S16 | `crates/starorg-plugin-net/` | Address table test for both families; `address_checked_on_every_connection`; redirect refused; callback state check; stop closes at once |
| S8 | S | A | S3 | Manifest keys of section 5, first-party-only rule | `manifest.rs`, `registry.rs` tests | Refusal table: one case per key and origin |
| S9 | L | B | S2 to S8 | The slot runner in the app behind cargo feature `relay-plugin` (off; it and `relay` exclude each other): feed gate to events, actions to services, modes and restarts, readiness from the package state, team slot, status, host Activity lines, secret store | `app/src-tauri/src/plugins/relay_slot/`, `app/src-tauri/Cargo.toml`, `telemetry.rs` (filtered feed) | Remaining hostile-plugin rows with a scripted guest; CI builds and tests both features |
| S10 | M | B | S9 | Install, update review, uninstall, block state: commands, contract types, mock. A join link with no plugin says which one it needs | `app/src-tauri/src/contract/plugins*.rs`, `app/src-tauri/src/deeplink.rs`, `app/src/lib/contract/` | `samples_match_the_committed_file`; update-flow tests; `install_and_block_without_a_restart`; the link test |
| S11 | L | B | S10 | Window: the generic plugin page, install and update dialogs, blocked and not-installed texts, "Installed plugin (sandboxed)" with version and hash, the sharing indicator from host facts | `app/src/components/settings/`, `app/src/lib/plugins.ts`, `app/src/lib/designer/team.ts` | Node tests for state-to-text; `npm run check`; a pass on the mock backend |
| S12 | M | B | S9 | Migration of [the relay plugin](relay-plugin.md): first-start settle, import at install, Remove saved sign-in | `crates/starorg-core/src/config.rs`, `app/src-tauri/src/tokens.rs`, slot | Tests: a 2.0 config and keyring fixture; marks honoured; nothing started; a config written by 2.3 while sharing gives `sharing() == false` when read as 2.1 reads it; a stale `Config::save` cannot switch sharing back on |
| S13 | M | B | S9, relay R3 | The real plugin package runs in a `relay-plugin` build against the in-process test relay (how it gets there: below the table) | an `#[ignore]` test that reads `STARORG_RELAY_PLUGIN` | The guarantees of party and fleet 4.3 and 14, re-run through the slot, by hand on Linux and Windows; the package's SHA-256 and the result written into this file |
| S14 | S | B | S9 | Store constant and state | `app/src-tauri/src/plugins/relay_slot/` | Store clippy and test line; state test |
| S18 | L | B | S9, S10, S12 | Port the app's relay tests to the slot, case by case: `relay/tests.rs` (66 tests), `relay/tests_off.rs` (6), `plugins/relay/tests.rs` (19) | `app/src-tauri/src/plugins/relay_slot/tests/`, with a table old name to new name in its header | Every old name is in the table with its new test, or with the reason why its subject no longer exists |
| S15 | S | C | owner: repos, keys, index, a published plugin release | Compile in the public keys and the index repository id | `crates/starorg-core/src/source/plugin_index.rs` | An install from the real index on Linux and Windows, by hand |
| S16 | L | C | S11 to S15, S18 | Switch over: `relay-plugin` into `default`, delete the built-in relay, `starorg-relay`, its window files and the `relay` feature; regenerate notices | see relay plugin, "What moves" | All gates; count test still 8; `cli-deps`; no `relay.rs` left; no old guarantee without a slot test (the S18 table is complete); S13 passed on the package that is published |
| S17 | M | C | S16 | Docs: privacy, user guide, Store listing, release notes, AGENTS.md rows, a truth note for the sandbox | `docs/` | Links resolve; frontmatter check |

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
| "All relay networking, sign-in and sharing code leaves the app" (owner's decision 4) | A guest has no socket, listener, browser or keyring, and the filter and the consent must not be in code the user installs | What leaves: the protocol, PKCE, exchange and renewal logic, the room picture. What stays: a WebSocket and POST client, the loopback callback, the group filter, Start and Stop sharing, the join link, the secret store, and the paths `/ws`, `/auth/login`, `/auth/exchange`, `/auth/refresh` (the full list is in the relay plugin, section 1). Paths in the plugin's manifest would not remove them: the compiled-in ceiling would have to name them. With no plugin installed none of it runs. Open 1 |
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
  other item below is off until you turn it on", the relay rows.
- [User guide](../../user-guide.md), [Windows](../../windows.md), the Store listing text.
- [Updates](../../updates.md): the second key pair and what it may sign.
- [CI](../../ci.md), [release](../../release.md), `AGENTS.md`: the new crates and the gate rows.
- A truth note `docs/plugin-sandbox.md` from this spec and the actual diff; this file then gets
  `status: done`.
- `docs/Home.md`, `docs/README.md`.

## 21. Open (recommended answer first)

**Owner's answers (2026-12-25):** 1, the split is accepted as described here. 2, yes: the sandbox
is on in the Store build, with the constant to turn it off. 7, in the public repository's release
environment, with the owner's approval. The rest stands as recommended until the owner says
otherwise.

1. **What "leaves the app" means.** Decision 4 is met for the relay protocol, the token logic and
   the room picture. The generic network client, the filter, the consent, the join link and four
   relay-shaped paths stay compiled in, because a sandboxed plugin has no I/O of its own (section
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
7. **Where packages are signed.** In the release environment of the public repository, with the
   residual of section 12. Otherwise on the owner's own PC, where CI only checks the signature:
   an account takeover alone then ships nothing, at the cost of a manual step for each release.
