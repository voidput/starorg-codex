---
title: "Plugin sandbox (2.2): WebAssembly plugins, first for the relay"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# Plugin sandbox (2.2): WebAssembly plugins, first for the relay

Phase P5 ("tier 3") of [the 2.x framework](v2-plugin-framework.md), cut down to what carries
**one** plugin in 2.2: the telemetry relay, which leaves the app and is installed from GitHub
([relay plugin](relay-plugin.md)). Draft; nothing here is built.

Owner's decisions (2026-12-25, final): the relay is no built-in plugin in 2.2; the sandbox is
built first and the relay is put on it; development is in a private repository with a public
mirror the app installs from; the party, fleet, called target and need-help panels stay in the
app and stay empty until the plugin is installed; all relay networking, sign-in and sharing code
leaves the app. Standing: the owner ships the relay while section 5 of the game maker's developer
terms is unresolved, and must be able to turn it off, also for people who already installed it.

**How to read the evidence.** "Checked" means read in this worktree on 2026-12-25 (file and line
given). "Research" means measured or looked up by the research pass of the same day and **not
repeated here**: versions, sizes, timings, licences, advisories, Store policy text and GitHub
behaviour are all research unless a file and line is given. Numbers marked "proposal" are choices
of this spec, not measured.

## 1. Objective and scope

In scope for 2.2

- One WebAssembly engine in the app, behind one crate, with hard limits on time and memory.
- One engine-neutral interface: events in, actions out, no host function a plugin can call.
- The capabilities the relay needs, each enforced in the host: filtered data, one user-typed
  network address, sign-in through the browser, secrets, timers, status, typed team input.
- Package format, signature, install from one official index, update review, uninstall.
- A block list ("stop list") that reaches installed copies.
- Tests with hostile plugins and hostile packages.

Not in 2.2 (waits; nothing here blocks it)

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
| The availability reasons are `NotInThisBuild`, `StoreBuild`, `Platform`, `Provider` | `crates/starorg-plugin-api/src/state.rs:64-70` |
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
| `so_event` | `(head: i32, head_len: i32, body: i32, body_len: i32) -> i64` | handle one event; the result is `ptr << 32 | len` of the answer, a JSON array of actions, or 0 for none |

- `head` is a small JSON object: `{"v":1,"t":"<type>","now_ms":<wall clock>,"mono_ms":<rising>, ...}`.
- `body` is raw UTF-8 for the three events that carry bulk text (`ws_text`, `http`, and the
  filtered `frame`), so a 4 MiB message is not escaped into a JSON string. Empty otherwise.
- Time and random numbers arrive in events. A guest has no clock of its own: on this target
  `std::time::Instant::now()` is expected to fail at run time (**not verified**; nothing was
  linked or run), so plugin code takes time as a number from the event.
- One call at a time, one thread per plugin, a fresh instance for every start. Nothing but the
  plugin's secrets survives a stop.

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
| `sign_in`, `sign_in_result` | `sign_in` | 32 random bytes on the user's click; then the code, or an error class |

**Actions (plugin to host).** An action without its capability is dropped and counted in the
audit list as a denial.

| Action | Capability | Host checks |
|---|---|---|
| `ws_open` | `user_origin` with `ws` | no argument: the host uses the saved address and the path `/ws`; refused in mode `idle` |
| `ws_send {text}` | same | text only, size and rate caps |
| `ws_close` | same | - |
| `http_post {id, route, bearer?, json?}` | `user_origin` with `auth` | `route` is a closed enum (`exchange`, `refresh`), mapped by the host to `/auth/exchange` and `/auth/refresh` |
| `sign_in_open {challenge}` | `sign_in` | only within 120 s after a `sign_in` event; the host adds the port and the state and opens `<address>/auth/login?...` itself |
| `secret_set {name, value}`, `secret_delete {name}` | `secrets` | `name` is one of the manifest's names |
| `timer_set {slot, after_ms}`, `timer_clear {slot}` | always | 8 slots, 50 ms to 15 min |
| `status {...}` | always | closed enum, section 11 |
| `team {...}` | `team` | section 10 |
| `help_ready {bool}` | `shared` with `help` | - |

There is no log action. Every Activity line is written by the host from fixed texts
(section 11).

**Versioning.** The event and action shapes are Rust types in `starorg-plugin-api` (module
`wasm`) with golden JSON fixtures under `crates/starorg-plugin-api/fixtures/wasm-v1/`. The relay
repository carries a copy and a test that fails on drift. This replaces the generated interface
file of PR8 for 2.2.

## 5. Capabilities and grants

New manifest keys, a minor of api `"1"`:

```toml
[capabilities]
signal_sources = ["game"]                        # as today: never a replay, never the mock
shared      = ["frame", "signals", "session", "help"]   # filtered by the user's groups
user_origin = ["ws", "auth"]                     # the one address in the host's own field
sign_in     = true                               # browser and loopback callback, by a click
secrets     = ["token", "door"]                  # kept by the host, per plugin and address
team        = true                               # may hand the host a team to draw
```

Rules

1. **First-party only in 2.2.** All six keys are refused unless the package is signed by a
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

**The slot.** 2.2 carries one plugin, so the app compiles in a **slot** for it instead of a
general loader: a manifest stub with the id `tools.starorg.relay`, registered like every
built-in, whose code is the sandbox runner. This is the stand-in pattern of
[the host spec](v2-plugin-host.md) section 12.

- With no package installed the slot is `Unavailable(NotInstalled)`; blocked, it is
  `Unavailable(Blocked)` (two new reasons in `state.rs`).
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
| R16 refuses loopback and private targets for sandboxed plugins; relays run at home and on this PC, and today's address rules accept them (`crates/starorg-relay/src/addr.rs`) | R16 stays for manifest-named `net` hosts. `user_origin` is another capability with another shape: the user types the address into a host field; the plugin cannot name a host, a port, a path, a method or a header; the only requests are a WebSocket upgrade on `/ws` and a POST to two fixed paths. T5's attack (reading `/api/snapshot`, posting `/api/trigger`) needs a GET or a free path, which do not exist. Added: an address that resolves to loopback, private or link-local needs one extra confirm in host UI, and the app's own ports (bridge, MCP, LAN view, overlay, the game's port) are refused as a relay address |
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
| Event queue | 256 entries (p); `frame` is latest-wins; queued `ws_text` bodies above 8 MiB in total close the socket (p) |
| Answer | at most 32 actions and 256 KiB (p) |
| `ws_send` | 64 KiB a message, 60 a second (today's caps) |
| Inbound WebSocket message | 1 MiB while sending only, 4 MiB while receiving (`publisher.rs:68-71`) |
| WebSocket timeouts | connect 15 s, send 10 s, ping after 45 s idle (`publisher.rs:54-63`) |
| `http_post` | 20 s, 64 KiB answer, no redirect, at most 6 a minute (p) |
| Secret | 8 KiB a value (p) |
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
2. The host writes the `shared` marker. A group turned off arrives as "nothing", so the plugin
   clears what the relay holds.
3. A group turned off takes effect in the host before the plugin is told.
4. The player's own life state is computed in the host (`crates/starorg-telemetry/src/life.rs`)
   and added before the filter, only while See my team is on and only with the pilot group.
5. Ended streams, replay and the mock never reach the plugin. The stream session check stays in
   the host.
6. Mode `idle` (the plugin is on, sharing is off and See my team is off): no `frame`, `signals`,
   `session` or `help` event is delivered and `ws_open` is refused. The plugin runs so that
   sign-in works.
7. Need help stays tied to the user's press (the 0.6 s hold, one call per 10 s). The `help`
   event carries place and system whatever groups are on; this is the one deliberate exception
   and is unchanged from today.
8. The preview in the window shows exactly what the host hands over.

Catalogue signals are not a substitute in 2.2: values are missing or renamed, location would need
an identity grant, and the host would stop enforcing the user's groups (research).

## 9. Network and secrets through the host

A guest has no sockets. A new crate, `starorg-plugin-net`, holds the WebSocket client, the POST
client, the loopback callback and the address check. Its dependencies are the ones
`starorg-relay` has today (Tokio, `tokio-tungstenite` with the OS TLS stack, `ureq`), so no new
third-party crate comes in.

- **Address**: the host's field, parsed by today's rules (`wss`/`https` to any host, `ws`/`http`
  only to loopback), plus section 6. A changed address stops the plugin, turns sharing and See my
  team off, and starts a fresh instance that gets only the new address's secrets.
- **WebSocket**: one connection per plugin. The host owns it, so a stop closes it at once and no
  hello can go out after a stop: a `ws_send` after `stop` is dropped. The two-second wait for a
  hello on its way (`HELLO_WAIT`) is not needed any more.
- **POST**: same origin, two fixed paths, no redirect.
- **Sign-in**: only after the user's click. The host binds `127.0.0.1` on a random port, makes
  the state, opens the browser at the saved address, checks the state in constant time, serves
  the fixed answer pages and hands the plugin the code. The plugin does PKCE (from host random
  bytes) and the exchange.
- **Secrets**: stored by the host in the OS keyring under plugin id, name and current address
  (the door also under the room). Passwords and pasted tokens are typed into host fields. The
  plugin does see the token, because the relay's hello carries it; what limits that is that the
  plugin's only network target is the token's own relay. Hiding the token would need
  relay-specific parsing in the host.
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
- The host empties the team at once on plugin stop, trap, block, removal, See my team off, stream
  end and address change, and drops a team that was not refreshed for 20 s (p).
- Alerts: the message carries three rising counters (downs, deads, helps). The host maps a rise
  to `team_down`, `team_dead` or `team_help` with fixed words; the existing 10 s cooldown applies.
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
  and address types, field dependencies, per-field errors, action buttons). **In 2.2 these are
  not added**: the slot's page is first-party UI over host-owned settings. The general form
  renderer waits for the second plugin.
- **First-party UI, in every version**: the Start sharing question, Stop sharing, the join-link
  dialog, the "sharing was on before the update" question, Never sent, the preview.
- **Dropped**: the five-step setup wizard. The one page opens at the first missing item.
- **Status**: a `status` action with a closed enum (off, connecting, waiting, connected,
  needs_sign_in, replaced, refused, unreachable), the accepted member name, one reason of at most
  120 characters, retry seconds and a sent count. The host shows its own room name. The reason is
  shown on the plugin's page only, never in the Plugins row, Activity or diagnostics.
- **Activity**: written by the host from fixed texts (socket open and close, close codes, sign-in
  results, settings changes), coalesced over 10 minutes as today.

## 12. Package and signature

- One file, `<id>-<version>.scplugin`: a zip with `plugin.toml`, `plugin.wasm`, `LICENSE`,
  `THIRD_PARTY_NOTICES.md` (new) and an optional `assets/icon.svg`. Limits as in
  [the repo structure](v2-plugin-repo-structure.md) section 4.
- A detached minisign signature, made with the updater's own tool (`tauri signer sign` with the
  version bound into the signed part), checked in Rust with `minisign-verify`, which becomes a
  direct dependency. **Not verified**: that a signature from that tool passes `minisign-verify`
  with legacy mode off, and how the tool wraps the signature file. Task S4 tests it first.
- **A new key pair.** The app updater's key never signs a plugin, and a plugin key can never sign
  an app update. Two public keys are compiled in: current and spare. The spare's private half
  stays offline. Lost key: sign with the spare, add a new spare in the next app version. Stolen
  key: block the affected versions, sign with the spare, drop the stolen key in the next version.

## 13. Install, update review, uninstall

**The index.** One official repository, `voidput/starorg-codex-plugins`, one generated file,
`index.json`: format number, plugins, versions with `sha256`, `size`, `url`, key id, `min_app`,
`yanked`, and the `blocked` list. It is generated from the per-plugin `entry.toml` files of the
existing design, so that design stays open. The app reads it like a patch repo: pinned numeric
repository id, the newest commit, the file at that commit, size caps, no token. There is no "add
a repository" in 2.2.

**Download.** From the plugin's own public repository's release. GitHub answers a release asset
with a redirect to another host (research), so the rule "no redirect is followed" is replaced for
this one request: exactly one redirect, from `github.com` to
`release-assets.githubusercontent.com`, `https` only, no credentials; then size, hash, signature.

**Checks before every install or update**: size and SHA-256 equal the index; signature valid by a
compiled-in key; signed version, index version and manifest version are equal; manifest id equals
index id and the slot's id; capabilities within the ceiling; package limits; `min_app`.

**At every load**: SHA-256 against `installed.toml`, then the stop list.

**Update review** (threat model R7, R8): no update installs by itself. The row says an update is
there; the dialog shows the version, the notes link and the capability difference. A version
lower than the installed one is refused, and the highest version seen for an id is kept after
removal. There is no rollback: a bad release is fixed by a higher version or by a block.

**Uninstall**: stops the plugin, closes its connection, empties the team, removes the package,
the grant and the plugin's secrets. The host-owned settings (address, room, name, groups) stay
unless the user ticks "also forget the relay address and room". Panels and designs that place the
four team parts stay and read "Needs the Telemetry relay plugin".

**On disk**: `<data>/plugins/installed.toml` and `<data>/plugins/packages/<id>/<version>/` as in
the repo structure, section 6. Debug builds only: a package in `<data>/plugins/dev/<id>/` loads
without index and signature and is labelled "unreviewed". A release build has no such path.

## 14. Block list

`blocked` in `index.json`: id, a version range or all, a reason code, a short text, a link, a
date. `yanked` in the same file means no new install and a warning for those who have it.

- A block needs no signature of its own: it can only stop something, never install or start it.
  That is the patch repos' trust (TLS, pinned repository id, protected branch).
- **When it is read** (p): before the plugin starts if the last good answer is older than 1 h,
  every 6 h while it runs, 30 min after a failure.
- **Offline** (p): the last list stays in force; a block never expires. A plugin with a network
  capability stops connecting when no list could be read for 7 days, and says so.
- The check is part of having a network plugin installed. It does not depend on "Check for
  updates" or on the patch-repo switch, and the install dialog says so.
- **What the user sees**: the plugin is stopped and its connection closed; the row reads "Stopped
  by StarOrg: `<reason>`" with the link; Remove and Remove saved sign-in still work; the four
  panels go empty with the same line. There is no override. A dev package with a blocked id is
  refused too.
- Lifting a block is removing the entry. It never restarts sharing.
- A block is also compiled in: `BLOCKED_AT_BUILD` in the app, empty by default, so an app release
  can carry a stop for PCs that cannot reach GitHub.

What a block cannot do is listed in [the relay plugin](relay-plugin.md), "Off switch".

## 15. Store build

- The engine is an interpreter, so there is no run-time machine code in the package.
- Policy 10.1.5 allows add-ons acquired with consent after the first download; 10.2.2 forbids
  dynamic code that changes the described functionality (research; text of version 7.20). The
  text supports an optional, described plugin. **Not verified**: no certification answer exists.
- Design: one constant, `SANDBOX_IN_STORE`. On: the Store flavour has the sandbox and, like every
  2.2 build, accepts only packages signed by a compiled-in key from the official index. Off: the
  slot is `Unavailable(StoreBuild)` and the page says where to get the other installer.
- Recommended: **on**, with the plugin described in the listing and in the certification notes,
  and a working relay and account for the tester. A refusal costs one rebuild with the constant
  off. This replaces "unavailable until the policy check" (threat model T15, Open 7) only if the
  owner accepts that the answer is a person's judgement (Open 1).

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
| `http_route_is_closed` | a route outside the enum never becomes a request |
| `secret_names_are_closed` | a name outside the manifest is refused; another address's secret is never delivered |
| `flooding` | 10 000 `ws_send`, `status`, `team` and `timer_set` in one answer and across answers: caps hold, memory flat |
| `three_overruns_fail_the_plugin` | `Failed`, socket closed, team empty |
| `stuffed_team` | 100 000 members, 1 MB names, NaN, control and bidi characters, unknown enum: caps hold or the message is refused; the serialised team contains none of the planted strings |
| `canary` | a synthetic handle and ship name placed in every raw-frame field never reach an event (the filter's `FORBIDDEN` pattern) |
| `nothing_is_logged` | with planted names in events, actions and the team: Activity, the log, the audit list and the diagnostics text contain none |
| `stops_empty_the_team` | the list of section 10, one case each |

Hostile packages

| Test | Proves |
|---|---|
| `zip_slip`, `absolute_path`, `symlink`, `nested_archive` | refused |
| `too_many_files`, `too_big_packed`, `zip_bomb` | refused by count, packed size and unpacked size |
| `wrong_hash`, `wrong_size` | deleted and reported |
| `unsigned`, `bad_signature`, `signed_by_the_updater_key` | refused |
| `signed_version_differs_from_manifest_or_index` | refused |
| `wrong_id`, `capability_above_the_ceiling`, `trusted_or_frames_key` | refused |
| `lower_version`, `lower_after_removal` | refused |
| `changed_file_after_install` | hash check at load refuses |
| `redirect_to_another_host`, `two_redirects`, `redirect_to_http` | refused |
| `index_too_big`, `index_bad_json`, `index_from_another_repo_id` | old state kept |
| `blocked_stops_a_running_plugin`, `blocked_survives_offline`, `seven_days_without_a_list` | section 14 |
| `every_written_path_is_under_data` | install writes nowhere else |

Gates: the AGENTS.md list for each step, `cargo deny` and `scripts/gen-notices.sh` when the
engine arrives, the Store clippy and test line, and the `cli-deps` rule with each new crate
name. `starorg-cli` and `starorg-mcp` link none of it.

## 17. Phases and tasks

Three phases. **A** adds crates nobody calls. **B** builds the slot behind a cargo feature that
is off, so the built-in relay is untouched and shipped builds do not change. **C** switches over
and deletes. After every task the workspace builds, the gates pass, and the built-in relay works
as it does today until S16.

Size: S up to a day, M two to three days, L a week.

| Id | Size | Phase | Depends on | What | Files | How it is checked |
|---|---|---|---|---|---|---|
| S1 | M | A | - | Split the pure rules out of `starorg-relay` into a new crate `starorg-share`: groups, filter, link, address, label rules, the invite half of `secret.rs`, the link scheme constant. `starorg-relay` re-exports them | `crates/starorg-share/`, `crates/starorg-relay/src/lib.rs`, the six per-crate edits | Every existing relay and app test passes unchanged; `cli-deps` |
| S2 | L | A | - | `starorg-plugin-wasm`: wasmi behind a trait, the rules of section 3, the four exports, limits of section 7. Raise nothing else | `crates/starorg-plugin-wasm/`, `Cargo.toml`, `deny.toml` if needed, `THIRD_PARTY_NOTICES.md` | The engine rows of the hostile-plugin table; `cargo deny`; installer size before and after written into this file |
| S3 | M | A | - | Event and action types with caps, strict parsing, golden fixtures | `crates/starorg-plugin-api/src/wasm.rs`, `fixtures/wasm-v1/` | Fixture round-trip test; one bad fixture per rule |
| S4 | M | A | - | Package reader, minisign check, `installed.toml`, version floor. First step: sign a file with the updater's tool and verify it | `crates/starorg-plugin-host/src/package.rs`, `installed.rs` | The package rows of the hostile-package table |
| S5 | M | A | S4 | Index types and stop-list evaluation in the core; the fetch and the one-redirect download in the net crate | `crates/starorg-core/src/source/plugin_index.rs`, `crates/starorg-net/src/plugin_index.rs` | The index, redirect and block rows, against an in-test server |
| S6 | M | A | S1 | Validated team input: output types and text rules move from `team.rs` to `starorg-share`; the rebuilding parser; aging | `crates/starorg-share/src/team.rs` | `stuffed_team`; today's team tests still pass |
| S7 | L | A | S1 | `starorg-plugin-net`: WebSocket, POST, loopback callback, address class check, own-port refusal. Moved code, new owner | `crates/starorg-plugin-net/` | Address table test for both families; redirect refused; callback state check; stop closes at once |
| S8 | S | A | S3 | Manifest keys of section 5, first-party-only rule, two new availability reasons | `manifest.rs`, `state.rs`, `registry.rs` tests | Refusal table: one case per key and origin |
| S9 | L | B | S2 to S8 | The slot runner in the app behind cargo feature `relay-plugin` (off; it and `relay` exclude each other): feed gate to events, actions to services, modes, team slot, status, host Activity lines, secret store | `app/src-tauri/src/plugins/relay_slot/`, `app/src-tauri/Cargo.toml`, `telemetry.rs` (filtered feed) | Remaining hostile-plugin rows with a scripted guest; CI builds and tests both features |
| S10 | M | B | S9 | Install, update review, uninstall, block state: commands, contract types, mock | `app/src-tauri/src/contract/plugins*.rs`, `app/src/lib/contract/` | `samples_match_the_committed_file`; update-flow tests |
| S11 | L | B | S10 | Window: the generic plugin page, install and update dialogs, blocked and not-installed texts, the sharing indicator from host facts | `app/src/components/settings/`, `app/src/lib/plugins.ts`, `app/src/lib/designer/team.ts` | Node tests for state-to-text; `npm run check`; a pass on the mock backend |
| S12 | M | B | S9 | Migration of [the relay plugin](relay-plugin.md): first-start settle, import at install, Remove saved sign-in | `crates/starorg-core/src/config.rs`, `app/src-tauri/src/tokens.rs`, slot | Tests: a 2.0 config and keyring fixture; marks honoured; nothing started |
| S13 | M | B | S9, relay R3 | The real plugin package runs in a `relay-plugin` build against the in-process test relay | test only | The guarantees of party and fleet 4.3 and 14, re-run through the slot |
| S14 | S | B | S9 | Store constant and state | `app/src-tauri/src/plugins/relay_slot/` | Store clippy and test line; state test |
| S15 | S | C | owner: repos, keys, index, a published plugin release | Compile in the public keys and the index repository id | `crates/starorg-core/src/source/plugin_index.rs` | An install from the real index on Linux and Windows, by hand |
| S16 | L | C | S11 to S15 | Switch over: `relay-plugin` into `default`, delete the built-in relay, `starorg-relay`, its window files and the `relay` feature; regenerate notices | see relay plugin, "What moves" | All gates; count test still 8; `cli-deps`; no `relay.rs` left |
| S17 | M | C | S16 | Docs: privacy, user guide, Store listing, release notes, AGENTS.md rows, a truth note for the sandbox | `docs/` | Links resolve; frontmatter check |

## 18. Requirements a sandbox cannot meet, and the alternative

| Requirement | Why not | Smallest alternative |
|---|---|---|
| "The host keeps no copy of the team" | The window draws from the host; the plugin cannot draw | One validated copy in host memory, emptied on every stop (section 10). The plugin's own copy is inside the instance and is dropped with it |
| The plugin never holds the token | The relay's hello carries the token and the exchange answer contains it | Secrets and network bound to one address; the token is delivered only to the instance started for that address |
| The host proves what leaves | The plugin builds the outgoing text | The host controls the input: the plugin has only filtered data, the settings, its own secrets and what the relay sent. It has nothing else to send |
| A clock in the plugin | No clock on the target | Time in every event |
| Sockets, TLS, a browser, the keyring in the plugin | No ambient access, by design | Host services (section 9) |
| A stop that reaches every copy | Offline PCs, changed builds, 2.0.x | Section 14 and the relay plugin's "Off switch" |

## 19. Which older tasks wait

Of PR8 to PR13 in [the repo structure](v2-plugin-repo-structure.md):

| Task | 2.2 | Waits |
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

1. **Store build.** Sandbox on, with the listing text and a constant to turn it off. Otherwise:
   off until a certification answer.
2. **The reserved id.** Keep `tools.starorg.relay` through the slot. Otherwise a new id, with
   every stored reference migrated.
3. **Install from a file.** Not in 2.2. A signed package verifies offline, so "Install from
   file" for signed packages is cheap to add when someone needs it.
4. **Seven days offline.** Keep. Otherwise a block on one GitHub address is defeated by a
   firewall rule; the cost is a relay on a network without internet (relay plugin, "What is
   lost").
5. **Private addresses.** One extra confirm, as in section 6. Otherwise R16 as written, which
   ends home-hosted relays.
