---
title: "2.x plugin framework threat model"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-28
---

# 2.x plugin framework threat model

What can go wrong when integrations become plugins, which rule in the 2.x specs stops each
case, and which test proves the rule. Phase P0 of [v2-plugin-framework.md](v2-plugin-framework.md):
written before any loader, host or bus exists. Nothing here is built.

## Scope and non-goals

In scope

- The plugin framework of the umbrella spec: signal bus, broker, plugin host, binding engine,
  device registry, the three runtime tiers, the `/v2` API, the MCP adapter.
- The 1.x surfaces the framework re-homes: the unauthenticated bridge routes and its trigger
  route, the app's MCP server over HTTP.
- What 2.0 (built-ins only, P1 to P3) must enforce, and what waits for P4 and P5.

Non-goals

- A program already running with the user's rights. It can read `config.toml`, the profile,
  `Game.log` and the app's memory without any plugin. Nothing here defends against it. The
  model does make sure a plugin is not a cheaper way to become that program.
- What the relay and the LAN view send. Both read the built-in raw frame and keep
  their own specs ([telemetry-relay.md](telemetry-relay.md), [telemetry-lan-view.md](telemetry-lan-view.md)).
  They appear here only where a plugin could reach them.
  Since 2026-12-23 the relay is a built-in plugin (`tools.starorg.relay`): its switch, state and
  audit lines go through the host, which gets the relay's host name, the groups and a fixed
  reason, never a token, password, invite, room, name or the relay's own words (canary tests in
  `app/src-tauri/src/plugins/relay/tests.rs`).
- The game's own telemetry service and the vendor's firmware. We only choose what we send.
- The legal question of the Virpil protocol facts (umbrella, open decision 3).
- Designs. Each sibling spec owns its mechanism; this document says what the mechanism must
  guarantee and links to the owner.

Decided upstream and not reopened: WebAssembly for tier 3; telemetry, the bridge and the MCP
adapter are built-in plugins; dependencies name plugin ids; no config key moves in 2.0; LEDs
only for the first Virpil cut.

## Design

### Assets

| Id | Asset | Why it matters | Where it lives today |
|---|---|---|---|
| A1 | Identity values: handle, ship name a player chose, shard, balance, character names, other players' handles | Leaving the PC without consent breaks the privacy promise | Raw frame in the hub; `Game.log` folds; owned-blueprint store. The bridge masks two keys only (`app/src-tauri/src/bridge.rs:93`) and serves six more as sent (`bridge.rs:98-105`) |
| A2 | The game-action path | A press the player did not make is automation, and may be destructive | `TelemetryHost::trigger` (`app/src-tauri/src/telemetry.rs:2912`), `TriggerGate` (`crates/starorg-telemetry/src/trigger.rs`) |
| A3 | The install and the profile: `global.ini`, `USER.cfg`, `profile.toml`, backups, `config.toml` | A wrong write breaks the game's text or leaves the telemetry line set | `starorg-core`; the app's data folders |
| A4 | The user's devices | A wrong report can change firmware state; the Virpil LED interface also has a flash-write report (umbrella 5.1) | Not opened by the app today |
| A5 | Network egress | The only way A1 leaves the PC | `starorg-net`, the relay, the updater |
| A6 | The app's own integrity | An update or a plugin that replaces code inherits everything above | Signed updater ([updates](../../updates.md)); `unsafe_code = "forbid"` (`Cargo.toml:57`) |

### Trust levels

| Level | Who | May hold | Never |
|---|---|---|---|
| L0 host | Kernel crates (`starorg-signals`, `starorg-plugin-host`, `starorg-devices`), the app shell, the first-party Svelte screens | Everything. Builds press origins. Owns device handles and sockets | Game I/O (umbrella 3.6) |
| L1 built-in | Rust plugins compiled in: telemetry, bridge, MCP adapter, Virpil | Trusted capabilities by manifest (install folder, `USER.cfg`, `Game.log`, the game's port, raw and 1.x frame classes). Grants implied by the switch | Build a press origin; send a HID report outside the allowlist; read another plugin's storage |
| L2 loopback API client | A local program over HTTP: OpenDeck, Edge Dash on the 1.x routes; `/v2` clients (P4); an AI client on the MCP port | 1.x routes: what the bridge serves, no token. `/v2`: what its token's scopes allow. MCP: game data tools; from 2.1 cockpit drafts behind their own switch (T18) | Raw frame; trusted capabilities; any press on `/v2` without the action scope |
| L3 third-party sandboxed | WebAssembly plugins (P5) | Only granted capabilities, through host functions | Trusted capabilities; loopback or private network; raw handles; input declaration (until decided) |

Two facts shape the model:

- L1 is trusted code, but it is still held to the manifest. The reason is P5: the broker,
  manifest checks and audit list must be the same code for every tier, exercised for two
  releases before a stranger's plugin meets them.
- L2 without a token is the weakest boundary in the app today. The bridge's guard checks
  `Host`, an optional `Origin` and `Sec-Fetch-Site` (`crates/starorg-bridge/src/guard.rs:20-49`).
  That stops a web page. It does not stop any local program, or any plugin that can open a
  loopback socket.

### Enforcement points

Five places carry the model. Sketches show the shape, not final code. Owners are named.

1. **The press origin is unforgeable** ([v2-plugin-host.md](v2-plugin-host.md), task H15).

   ```rust
   // starorg-plugin-host; this crate takes the workspace lints (unsafe forbidden).
   // Shape owned by v2-telemetry-plugin.md section 6; names follow it.
   pub struct Press { origin: Origin, /* .. */ }   // private fields, no public constructor,
                                                   // no Deserialize, no Default
   enum Origin { Ui { window }, ApiClient { plugin }, DeviceInput { device, input, seq } /* P4 */ }

   // The handle a consumer holds. No origin argument, no "triggers on" argument: the host
   // fills both. A DeviceInput press (P4) is made by the host from a report it read itself.
   pub trait ActionPort {
       fn press(&self, action: &str, hold_ms: Option<u32>, confirmed: bool) -> TelemetryTriggerResult;
   }
   ```

   Today the caller passes `triggers_active` in (`telemetry.rs:2917`). In 2.x the host reads
   the switches itself.

2. **Signal classes are fixed in the catalogue** ([v2-signals.md](v2-signals.md)).

   ```rust
   pub enum Class { Plain, Identity }                    // per signal, not per family
   pub enum FrameClass { Raw, BridgeV1 }                 // built-in only; not in the catalogue
   pub enum Source { Game, Replay, Mock }                // on every value
   pub struct SubOptions { pub sources: Sources, /* .. */ }   // default: game only
   ```

   A free-text field in any family is `Identity`. The two frame classes (the raw frame, the
   1.x bridge frame) have no grant that reaches them.

3. **Device reports pass a host filter** ([v2-devices-and-bindings.md](v2-devices-and-bindings.md)).

   ```rust
   pub struct HidGrant { pub vendor: u16, pub usage_page: u16, pub feature_reports: Vec<u8> }
   // Per driver: a command allowlist inside the driver crate (v2-virpil-leds.md, proto.rs).
   // The devices spec calls this the refused list:
   pub const NEVER: &[ReportPattern] = &[/* flash write; refused for every tier */];
   ```

4. **Network targets are checked after resolution** ([v2-plugin-host.md](v2-plugin-host.md), P5).

   ```rust
   pub enum NetRefusal { NotInManifest, Loopback, Private, LinkLocal, Unspecified, Multicast,
                         MappedOrTranslated, RedirectLeftGrant }
   // Resolve, classify every address, connect to the checked address, send the granted host
   // name. A redirect is a new target and is checked again.
   ```

5. **Manifest validation refuses by tier** ([v2-plugin-host.md](v2-plugin-host.md)).

   ```toml
   # Refused for a third-party plugin, whatever the user answers:
   [capabilities]
   trusted = ["install", "user-cfg", "user-folder", "pick-folder", "app-data"]   # built-in only, as is every `trusted` name
   publish = ["control.*"]         # built-in only, as is `frames`
   signals = ["identity.*"]        # wildcard on identity: must be listed by name
   net = ["127.0.0.1", "localhost", "10.0.0.5", "printer.local"]
   # kind = ["device"] together with any `signals`
   # inputs together with `signals`, `net` or `[depends]`
   ```

   `user-folder` can change a player's binds. Its one user, Settings backup, writes only on a restore
   the player confirmed against a comparison (a stamp of the files shown), with the game closed, after
   a copy of the files in place, and only to paths under `user/` or `USER.cfg` whose links stay
   inside the install or the shared `user/`. `pick-folder` writes only below a folder from the
   system dialog, and deletes there only files its own `copy.json` lists.

### Threats

Each threat: the scenario, the rule that stops it, the check that proves the rule, and what
is left. Rule ids (R1 to R38; not the umbrella's research tasks R1 and R2) are listed per
owning spec at the end. "2.0" or "P4"/"P5" says when the rule must hold.

#### T1. Malicious third-party plugin (P5)

- Scenario: a plugin offered as "ship status lights" asks for `signals`, `hid` and `net`, then
  reads what it can and sends it out, or writes junk to a device.
- Rule: R1 capability-only host functions, no ambient file or socket access;
  R2 built-in-only capabilities refused in the manifest; R3 `identity.*` by name with its own
  prompt, louder with `net`, default no; R4 per-call time and memory budgets, a trap marks the
  plugin failed; R5 storage is per plugin, capped, removed on uninstall (**amended
  2026-12-29**, [plugin sandbox](plugin-sandbox.md) 22.9.5: kept or deleted as the user answers
  at uninstall; kept data is listed and can be deleted there).
- Check: manifest refusal table test (one case per refused combination); a test plugin that
  calls every host function without a grant and gets a refusal each time; budget overrun test.
- Residual: a plugin granted `net` and a public signal can still report play habits (when the
  game runs, which ship class). The grant prompt must say so in plain words.

#### T2. Compromised plugin repo or update (P5)

- Scenario: the repo a user added is taken over. The next version asks for `identity.*` and
  `net`, or keeps its manifest and changes its code.
- Rule: R6 pin by content hash; R7 every update waits for the user, and shows the capability
  diff; R8 a version lower than the installed one is refused unless the user removes the
  plugin first; R9 a plugin update never rides the app updater and never changes app code.
- Check: update flow tests: changed hash without approval does not load; added capability
  shows in the diff; lower version refused.
- Residual: same manifest, hostile code. Hash pinning proves "what was reviewed", not "who
  wrote it". Signing narrows this (Open 1). A user who approves without reading is not stopped.

#### T3. Id impersonation

- Scenario: a third-party manifest claims `tools.starorg.telemetry`, or a display name equal to
  a built-in's, to inherit its switch, its grants or the user's trust.
- Rule: R10 built-in ids are a compiled-in set and a loaded manifest with one of them, or with
  a reserved prefix (`tools.starorg.`, and `com.voidput.` from before 2.0.0-alpha), is refused; R11 grants are stored against id plus content hash for tier 3,
  so a new artefact under an old id starts with nothing; R12 the Plugins list shows id and
  tier next to every name; a dependency on a built-in id resolves to the built-in only.
- Check: 2.0: unit test over compiled-in manifests (unique ids, one owner per signal family;
  umbrella section 11). P5: loader test with a colliding id and a colliding name.
- Residual: look-alike ids (`tools.starorg-app.x`). The tier label is the defence.

#### T4. Local web page reaching the bridge or `/v2`

- Scenario: a page in the user's browser fetches `http://127.0.0.1:<port>/api/snapshot`, or
  posts to `/api/trigger`, or rebinds a DNS name to loopback.
- Rule: R13 the exact-name `Host` check and the `Origin` / `Sec-Fetch-Site` check stay on
  every route, old and new (`guard.rs:28-49`); R14 `/v2` needs a per-client token on every
  request, compared in constant time, with no cookie, no token in a URL and no CORS allow
  header; R15 the action scope is separate from every read scope and off by default.
- Check: the bridge's existing guard tests keep passing byte for byte (P1 goldens); new `/v2`
  tests: no token 401, wrong scope 403, foreign `Origin` 403, `OPTIONS` preflight refused.
- Residual: a browser extension with host permissions is a local program (non-goal). The 1.x
  routes carry identity fields with no token (T6).

#### T5. A plugin with `net` reaching loopback or private addresses (P5)

- Scenario: a plugin granted `net = ["example.org"]`, or any name that resolves to
  `127.0.0.1`, reads `/api/snapshot` (ship name, shard, tracked contract) with no identity
  grant. If the user enabled bridge triggers for a key deck, it posts `/api/trigger`
  (`bridge.rs:665`, gated only by `allow_triggers` at `bridge.rs:718` and the approved list at
  `bridge.rs:729`) and presses with no action grant. It can also reach the MCP port, the
  game's own port, a router or a NAS.
- Rule: R16 enforcement point 4: loopback, private, link-local, unspecified, multicast and
  IPv4-mapped or translated IPv6 targets are refused after resolution, on every connection
  and every redirect; the socket is opened by the host to the checked address; R17 manifest
  `net` entries are host names, not addresses, and no wildcard top-level entry.
- Check: table test over address classes for both families; a resolver stub that answers
  public first and loopback second; a redirect to `http://127.0.0.1`; a name with both a
  public and a private record.
- Residual: a public host the attacker runs. That is what the `net` grant means, and it is
  named in the prompt. Timing of the plugin's own requests is a covert channel (T8).

#### T6. Identity leaving through non-identity paths

- Scenario, three variants. (a) The 1.x bridge frame is not identity-free (`bridge.rs:98-105`),
  and any local program reads it. (b) A `mission.*` title carries another player's handle
  (`app/src-tauri/src/lan/project.rs:15-17`). (c) An MCP tool result carries character names
  to a model off the PC: `owned_by` does today (`crates/starorg-mcp/src/tools.rs:212`).
- Rule: R18 the 1.x bridge frame is a built-in-only class, served only by the bridge plugin on
  the 1.x routes, never on `/v2` and never to tier 3; R19 class is per field, and every
  free-text field in every family is `Identity` (enforcement point 2); R20 no MCP tool reads
  the bus or presses an action in 2.0; live tools (P6) are declarative, rendered by the host
  from signal ids, so plugin code never builds a tool result; R21 the MCP token is new at
  every start and the switch is session-only, as today.
- Check: catalogue test: every `Text` signal has class `Identity`, except a short named list
  of closed-vocabulary values (catalogue version 1: `ship.class`, `game.channel`,
  `game.locomotion`; [v2-signals.md](v2-signals.md) Open 9); a canary test in the
  style of the LAN view's (a synthetic handle placed in every mock field must not appear in
  any `Plain` signal, any `/v2` body or any tier-3 delivery); MCP tool list golden unchanged.
- Residual: (a) stays as it is in 2.0 under the umbrella's assumption (Open 2). (c) stays as
  it is (Open 3); [privacy](../../privacy.md) must name both. Numeric values can identify too
  (an unusual balance), which is why balance is `Identity`.

#### T7. Colluding plugins (P4, P5)

- Scenario: plugin S (a sink with `signals` and `net`) tells plugin D (an input driver) when
  to fire. Together they are a signal-to-action path neither could be alone. A second form
  needs no second plugin: a driver with outputs and inputs on one device learns game state
  from the LED values the binding engine sends it.
- Rule: R22 a plugin that declares inputs gets no `signals`, no `net`, no `[depends]` and no
  storage another plugin can read; R23 no plugin-to-plugin call or message exists outside the
  bus, and the bus has no plugin-written families in 2.x; R24 for tier 3, one plugin is an
  output driver or an input driver for a device, never both.
- Check: manifest refusal tests for each excluded pair; an API-surface test that the host
  trait has no "send to plugin" function.
- Residual: side channels the host cannot close (a sink blinks an LED that a camera-equipped
  input device reads). Accepted. The first-party Virpil driver does both roles in P4; it is
  reviewed code with no `net`.

#### T8. Faked hardware input events and the player-initiated rule (P4)

- Scenario: a driver raises `button 12 down` with no finger on the button, on a timer or on a
  hint, and the binding engine presses the bound action.
- Rule: R25 only the host builds an origin (enforcement point 1), and a `DeviceInput` origin
  needs a report the host itself read from the device, by sequence number; R26 one event, one
  press; per-device rate limit; events that arrive while the provider is not `running` are
  dropped, never queued; R27 `DANGEROUS` actions keep the on-screen confirmation from any
  input; R28 every press is in the audit list with its origin.
- Check: binding-engine tests with the mock device: event without a host-seen report refused;
  burst above the cap dropped and counted; event during `waiting` produces no press after
  resume; dangerous action from an input returns the confirmation refusal.
- Residual: for a built-in, the driver's decode is trusted code. For tier 3 it would not be;
  input drivers stay first-party under the umbrella's assumption (Open 4).

#### T9. Signal-to-action automation

- Scenario: a binding, a settings field, an imported bindings file or an API call maps
  "shields below 20 %" to "press power triage".
- Rule: R29 the binding schema has two closed kinds, signal to output and input to action;
  the profile loader and the import path refuse anything else, and nothing in the engine
  takes a signal as the source of an action; R30 no host function, `/v2` route or MCP tool
  takes "when X then press"; the `/v2` action route is one request, one press, like the 1.x
  one.
- Check: a serde test that an action binding with a signal source fails to parse; a profile
  migration test that schema 4 holds only the two kinds; the manifest schema test has no
  field that names both a signal and an action.
- App switches (`app_switch_set`, [cockpit-controls.md](cockpit-controls.md)) are under R29 and R30 too: no
  alert rule, page rule, `show` rule or signal flips one, no plugin, `/v2` route or MCP tool reaches it, and one
  press is one request. The list is a closed enum; a display may call it, a paired device, a stream, the game
  overlay and a draft may not (`REMOTE_NEVER`, `draft_blocks`). Starting the relay, the stream overlay,
  the bridge or Dumper's Repo only asks in the main window, whatever was on before.
- Residual: a 1.x-style API client can poll and press on its own. That is true today and it
  is the client author's code; the action scope and its prompt say so.

#### T10. Hostile imported bindings file

- Scenario: a shared "panel layout" binds a harmless-looking button to a destructive action,
  or is built to exhaust memory.
- Rule: R31 import is data only, size-capped and validated against the catalogue and the
  target device; every input-to-action line is shown before it is saved; R27 still applies at
  press time.
- Check: import tests: oversized file, unknown signal id, unknown action, wrong device id.
- Residual: a user who accepts the list unread. The confirmation on `DANGEROUS` remains.

#### T11. Replay or mock data driving outputs

- Scenario: a replay of an old session lights LEDs, feeds the overlay or reaches the bridge as
  if it were live. A replay of someone else's recording carries their identity values.
- Rule: R32 every value carries its source; every subscriber declares what it accepts, default
  game only; the bridge keeps its 1.x behaviour exactly, which means it asks for all three
  sources (assumption, [v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md) Open 2); a press is refused unless the
  provider's source is the game (as today: mock and replay never reach a game).
- Check: bus tests per source and subscriber; P1 goldens (mock only) show the bridge's bytes
  unchanged; a press during replay returns the existing refusal.
- Residual: a user who opts a sink into replay sees replayed values on it. By design.

#### T12. Hostile HID descriptors and the flash-write report

- Scenario: (a) a device, or a cheap board posing as vendor `0x3344`, presents crafted
  descriptors, odd report lengths or a flood of input reports. (b) Any code path sends the
  flash-write report and changes or bricks firmware.
- Rule: R33 the host opens devices, matches vendor, product, interface and usage page (never
  an OS device number), bounds every read by the declared length, parses identity replies
  with length checks and no indexing past the buffer, caps writes and reads per second, and
  closes on stop; R34 three layers for writes: the manifest's report ids, the driver's command
  allowlist, and the host's never-send list, which holds the flash report and is checked for
  every tier including built-ins. The app never installs a udev rule or a driver.
- Check: `starorg-devices` tests with the mock device: short, long and empty reports;
  property test that no byte sequence accepted by the Virpil encoder matches the never-send
  pattern; a test that a built-in asking the broker for the flash report is refused and
  audited; fuzz-style table of identity replies.
- Residual: a bug in the HID library or the OS HID stack, below our code. The library is
  chosen for no `unsafe` in our crates and a licence `cargo deny` accepts (umbrella 5.3). A
  look-alike device gets LED frames meant for a Virpil; frames are 37 bytes of colour data.

#### T13. Provider crash, poisoned locks, an in-flight press

- Scenario: the telemetry plugin panics on a frame. Today its helper takes a poisoned lock and
  carries on (`telemetry.rs:778-779`), and `forward` holds the state lock across the hub push,
  alerts and folds (`telemetry.rs:1270`) while a press takes the same lock (`telemetry.rs:2931`).
  A press may be in flight (`trigger.rs:259-277`).
- Rule: delivery happens outside provider locks (umbrella 3.6; owned by
  [v2-signals.md](v2-signals.md)); a failed provider moves to `failed`, dependents to
  `waiting` with the reason, outputs go to their "game not running" state and devices get the
  reset; a press whose answer never came is reported as unknown and **never retried**; no
  restart replays inputs (R26); the `USER.cfg` line is still removed when the user switches a
  failed telemetry plugin off.
- Check: host state tests: panic in publish, panic in a subscriber, panic while a press is in
  flight; a test that a subscriber callback can call a press without deadlock; a test that
  the LED reset is sent on `failed`.
- Residual: a panic between sending the press and reading the answer leaves the game having
  acted with no record of the outcome. The audit line says "unknown". A panic in a thread the
  plugin spawned is silent unless the plugin reports it; the host needs a heartbeat
  ([v2-telemetry-plugin.md](v2-telemetry-plugin.md)).

#### T14. Downgrade to a 1.x build

- Scenario: a user installs 1.x over 2.x. The old build reads files the new one wrote.
- Rule: no `config.toml` key moves in 2.0 (umbrella section 8), so 1.x reads the same
  switches and the `USER.cfg` line matches what it shows; plugin state that is stored (plugin
  storage in P3, grants in P5) lives in new files 1.x never reads, the audit list is memory
  only in 2.0, and a new key (`[experimental] devices`, assumed) is an addition a 1.x build
  keeps on write; a future switch that turns the
  unauthenticated 1.x routes off must be `[bridge] enabled` itself or sit above it, because a
  1.x build ignores unknown keys and would serve the routes again; profile schema 4 follows
  the release rule in [release](../../release.md) ("Profile compatibility").
- Check: a test that a 2.0-written `config.toml` with every plugin switched on and off parses
  in the 1.x `Config` reader to the same switch values (kept as a fixture of the 1.x key
  set); what a 1.x build does with `schema = 4` and a `[devices]` table is read from the code
  in [v2-devices-and-bindings.md](v2-devices-and-bindings.md) section 8 (`Profile::migrate`
  returns early for `from >= PROFILE_SCHEMA`, `crates/starorg-core/src/state.rs:211`; a 1.x
  save writes `schema = 3` and keeps the unknown table). **Verify**: the same on a real 1.x
  build.
- Residual: bindings are ignored by 1.x and LEDs keep their last frame until the device is
  replugged or reset, if 2.x was killed and never sent the reset. Release notes say so.

#### T15. The Store build

- Scenario: the Store flavour gains a way to run code the Store did not review, or a feature
  fails closed in a confusing way, or HID access differs inside the package.
- Rule: every plugin crate builds under `--features store`; a plugin not in a build is
  `unavailable`, not `failed`; tier 3 ships in the Store build only after the policy check
  (umbrella section 4, **Verify**), and is `unavailable` there until then; plugin files live
  under the app's own data folder, which Windows redirects for a packaged app
  ([windows](../../windows.md)); no plugin touches the update path.
- Check: the existing Store clippy and test gate; a state test for `unavailable`; a manual
  line in the Windows test checklist for HID from the packaged app.
- Residual: HID behaviour from the MSIX is unknown until tested on hardware (research task
  R1 in the umbrella).

#### T16. Built-in code escaping the model

- Scenario: the "only the host builds an origin" rule rests on no `unsafe`. But in 2.0 three
  built-ins are trait implementations inside the app crate, which denies `unsafe` with two
  allowed functions (`app/src-tauri/Cargo.toml:144-150`) instead of forbidding it.
- Rule: the origin type, the broker and the never-send list live in crates that take the
  workspace lints; every new crate has `[lints] workspace = true`; the app crate's allowed
  `unsafe` stays at the two named functions.
- Check: a test that walks `crates/*/Cargo.toml` and fails on a crate without the workspace
  lints; a test that counts `allow(unsafe_code)` in the app crate (two); the `cli-deps`
  pattern and `no_http.rs` list each new crate (`.github/workflows/ci.yml:113`,
  `crates/starorg-cli/tests/no_http.rs:11-24`).
- Residual: a first-party bug. Review is the defence, as for the rest of the app.

#### T17. Hostile content pack

- Scenario: a `.codexpack` or pack folder from a stranger (shared in a chat, later a pack
  repository) is built to escape its folder (traversal names, links, a link swapped in while it
  is read), to exhaust memory or disk (a zip bomb, a lying size, thousands of entries), to crash
  or confuse a decoder (a malformed sound, a sound whose headers lie about its length), to
  mislead (a name or label with direction overrides, a look called like another), or to carry
  someone else's recordings under a licence they never gave. Its JSON documents may be built to
  break the designer's parser.
- Rule: R35 a pack is data with no capability ([v2-content-packs.md](v2-content-packs.md)
  sections 1 and 7): nothing in it runs, is fetched from or is used as a path; the container is
  read into memory under every limit (32 MB file, 64 MB unpacked, 256 entries, per-file caps,
  100:1 ratio over 1 MB, reads stop one byte past the cap), with allowed names only, no link,
  device, encryption or nested archive; a dev folder file is re-checked at read time (the
  opened file must be the one listed). Sounds pass only the own-sound check (WAV, Ogg, MP3 by
  content, 2 MB, 10 s) and are decoded only by the window's existing path, which also binds
  the decoded length; looks and panels are JSON text checked by the designer when opened.
  Installing writes only `<data>/packs/` from the checked copy (by preview token, 128 random
  bits, one store, spent by install or cancel), changes no setting and no gate; every stored
  file is checked against its SHA-256 on every read; a pack id is never a name, and only ids
  reach the diagnostics report. Pack sounds play on the PC only: LAN view and the stream
  overlay get no pack bytes and play the severity tone. The store's own
  names are never a pack id, it deletes only folders holding its own marker for that very
  place, and it never follows a link; an older pack's `LINES.md` text is never spoken or
  sent on; the preview names the settings that name the pack's id already; an exported sound
  is rebuilt without its tags or refused.
- Check: `app/src-tauri/src/packs/tests.rs` (oversize, zip bomb, traversal, links, devices,
  encryption, duplicates, nested archives, wrong or newer format, a link swapped in under a
  read, a tampered `installed.json`, SHA mismatch for sounds and looks, racing installs,
  diagnostics without names or paths); `packs/tests/review.rs` (store-owned names, failed and
  cut-short installs, the sweep, links at pack folders, versions apart by case only, text from
  a tampered index); `starorg-core` `sound_strip.rs` (tagged WAV, MP3 and Ogg canaries);
  `contract/tests_packs.rs` (preview writes nothing,
  token reuse, guessing and another store's token, racing previews, settings unchanged by
  install and remove, a pack sound falling back when switched off or removed, an export of a
  seeded state holding no secret); `tests/real_packs.rs` (the same on the real backend).
- Residual: decoder bugs in the webview (WebView2, WebKitGTK and GStreamer) on a crafted
  sound; a misleading but clean name; licences of shared sounds, which the app does not
  check (the Export dialog says so); on export, sound hidden in the samples themselves or in
  padding inside audio frames (only tags are removed). On Windows the store's read-only flag is
  cleared before a remove. A dev folder file must be the one that was listed: by device and
  inode on Unix; on Windows std has no stable file identity, so by creation time, write time
  and size, which another program already running as the user could forge (a junction, which
  needs no administrator, is refused when the folder is listed, as any link).

#### T18. Hostile or mistaken cockpit draft over MCP (2.1)

- Scenario: an assistant connected over MCP, or a program with the user's rights writing into the
  drafts folder, hands in a design ([mcp-cockpit-designs.md](mcp-cockpit-designs.md)) that hides a
  dangerous action behind a harmless label, shows who the player is, writes over a panel other
  cockpits use, swaps itself for another version under the player's click, names a path as an id, or is
  built to exhaust memory or disk. Or text in a design the player **imported** from a stranger
  reaches the assistant through `design_read` and steers it (prompt injection).
- Rule: R36 the assistant drafts, the player saves. The tools exist only while a switch of their own
  is on (off by default, read at every list and call); none saves, replaces, deletes, opens, shows or
  presses anything, and `cockpit-layouts.json` is only read by them. A draft is data in one folder:
  size and nesting caps before parsing, ids by a strict grammar, no link followed, 16 at once, 14 days.
  The app reads it as an import (T17's parser rules): dangerous actions out unless ticked, every button
  with its real action, identity signals named. A save names the round the player saw and runs with the
  folder locked, so an unseen round is never saved; a Replace names what else uses a panel, asks when the
  file was saved since the assistant read it, and keeps the player's own version. A panel the draft names but
  does not carry stays missing after a save, so no button gets in that the card did not list. `design_picture` is drawn from
  the document with sample values, never from the screen; the page's rules (CSP) stay as they are.
- Rule: R20 holds: no design tool reads the bus. Names and texts of the player's designs do leave to
  the client: the switch and the privacy page say so. Answers carry only the fields the designer
  knows, no path, no device or monitor name; every time in a picture is UTC.
- Check: `crates/starorg-mcp/tests/designs.rs` (both transports: off means neither listed nor callable;
  the layouts file byte for byte after every tool; caps, links, ids, floods, a shared list of bad
  examples that the app's parser reads too), `contract/design_drafts.rs` (rounds, the watch ending with the
  switch), `app/tests/designerdrafts.test.ts` (Replace, bring back, a wrong `own`),
  `app/scripts/render-design-drafts.cjs` (the page, and pictures under the app's CSP).
- Since 2.3 the player can comment on a draft, go back a round and put a draft on one display
  ([threats and rules](mcp-cockpit-designs.md#live-drafts-comments-and-a-draft-on-a-display-23-2026-12-30)).
  R36 stays: a tool reads and answers comments and can neither write nor delete one, and none shows a draft or
  hears where it is shown. A draft on a display presses nothing: `display::guard` refuses that display's
  acting commands in Rust until it has heard of the stop. It is in memory only, and no overlay, paired device, bridge or
  plugin has a route to it. Check: `crates/starorg-mcp/tests/live_drafts.rs`,
  `contract/tests_design_draft_live.rs`.
- Residual: text in an imported design is given to the assistant as data and the tools say so, but
  what a model does with it is not ours to enforce; it can at worst hand in a draft here, and use whatever
  other tools the player gave it.
  A program with the user's rights could write the layouts file directly; drafts give it nothing more.

#### T19. Screen capture for mining auto-read (2.3)

- What it can see: [mining auto-read](mining-auto-read.md) reads the mining scanner and the
  refinery screen from pictures of the game window. A picture of the game can hold far more than
  those numbers: other players' handles, chat, the player's own handle, ship names, the wallet
  balance (A1). A picture of the desktop could hold anything the user has open.
- Scenario: a plugin asks for pictures to read something else; a third-party plugin gets them
  and sends them away; the reader keeps running when the game is not in front and catches
  another window; pictures end up in a log, a diagnostics report, a crash dump or a file.
- Rule: R37 `screen` is its own capability (`[capabilities] screen = true`), apart from
  `trusted`. It is **never granted to a third-party plugin**, loaded or built in with
  `party = "third"`; in this version it is granted to **no plugin at all**: the registry refuses
  a first-party built-in that asks with "not available in this version". When the built-in
  reader comes, these hold before it is granted:
  - Who may ask: the built-in mining reader only.
  - Consent: off by default, its own switch, and a visible "reading the screen" mark while
    it is on.
  - Scope: it reads only while the game window is in front and stops at once when it is not;
    only the scanner and refinery regions, never the desktop.
  - Data: pictures stay in memory in the reader; only the parsed numbers and words leave it.
    No picture is saved, sent, logged or put in a diagnostics report.
- Check: `starorg-plugin-host` `registry_tests.rs`
  (`screen_is_refused_for_a_third_party_and_not_available_to_a_first_party`);
  `starorg-plugin-api` `tests/manifests.rs` (`screen` parses; every existing manifest leaves it
  off); the app's `plugins` tests (no built-in asks for it).
- Open: the capture way on each platform. Windows: what the Store build may do under its
  capabilities (T15). Linux Wayland: the system's screen-sharing portal asks the user each
  session, and KDE behaviour is not checked yet; X11 lets any program read the screen, so the
  focus rule is the app's own. How the "game in front" check works on each desktop
  ([game overlay](game-overlay.md) already reads it on KDE through KWin).
- Proposed (2026-12-30, not agreed): the owner wants plugins to extend text reading. The
  [screen reader](screen-reader.md) keeps this rule: the app reads the picture, a plugin names the
  fields and gets checked numbers and listed words, never a picture or free text.
- Residual: any program with the user's rights can already take pictures of the screen on X11
  and Windows; this rule only keeps the app and its plugins from adding one more way.

#### T20. A private patch repo's access token leaking or reaching too far (2.3)

- Scenario: the GitHub access token of a private patch repository ([private patch repos](private-patch-repos.md))
  ends up in `config.toml`, a log or Activity line, a diagnostics report, a contract sample, a view sent to
  the window or an error message; a redirect carries it to another host; the transport made for one repo
  is used for another; a token that can do more than read one repository is pasted; or a repo marked
  private is asked without its token, as a public one.
- Rule: R38 the token lives only in the app's token store (OS keyring, or the owner-only file when
  there is none) under a slot per repo; `config.toml` records `private = true` only. It is read only
  where a transport is made, and sent only in the `Authorization` header of requests to `api.github.com`
  over HTTPS, through a transport bound to that one repository (another address is refused before a
  request). No redirect is followed. Only fine-grained tokens are taken; every type that holds one
  prints `[redacted]`. A private repo without its token is not requested. Remove deletes the token
  first and removes nothing if that fails. The CLI and MCP never open the store.
- Check: `crates/starorg-net/src/patch_repos.rs` tests (token only to the API host, never across a
  redirect, refused for another repo, 401/403/404 words without the token);
  `app/src-tauri/tests/real_patch_repos.rs` (token in no file, view, diagnostics or log; missing token
  means no request; Delete token and Remove delete it); `RepoToken::parse` tests.
- Residual: anyone with the user's rights can read the keyring entry or the fallback file, as for every
  other token the app keeps. A token shared across an org is readable by every member who has it, and
  GitHub sees which account's token read the repository.

### What 2.0 must enforce, and what waits

| Rule area | 2.0 (P1 to P3, built-ins only) | P4 | P5 |
|---|---|---|---|
| Press origin built by the host only; switches read by the host | yes | extended to `DeviceInput` | same |
| No signal-to-action binding kind | yes (schema 4 has one kind in use) | both kinds, still closed | same |
| Source tag and accept set, default game only | yes | same | same |
| Field classes; text is `Identity`; two built-in-only frame classes | yes | `/v2` serves by class | grants per class |
| HID: host opens, three write layers, never-send list | yes | input reads | third-party output drivers |
| Delivery outside locks; failed and waiting states; no press retry | yes | same | plus budgets and traps |
| Manifest check on built-ins (unique ids, one owner per family, no cycle) | yes, unit test | same | loader refusals by tier |
| Workspace lints on every crate; CLI and MCP link none of it | yes | same | same |
| Audit list: grants, denials, presses; ids and counts, no values | yes | plus input events | plus net refusals |
| `/v2` token, scopes, action scope apart | no (`/v2` not built) | yes | same |
| Input exclusions (no signals, net, depends) | no inputs exist | yes | plus "output or input, not both" |
| `net` target check after resolution | no third-party `net` | no | yes |
| Hash pin, update diff, version floor, signing | no loader | no | yes |
| Prompts for grants | none; implied by the switch | scope prompt for `/v2` | yes |

2.0 adds no new way for identity to leave the PC and no new way to press. Its new surface is
HID output to one vendor and a refactor of who reads the hub. The work in 2.0 is to build the
enforcement points so they are in use, and tested, before P4 and P5 depend on them.

### Rules each other spec must contain

A sibling spec is not done until each rule below is in its text and each check in its "Tests
and gates". Rule ids match the threats above.

[v2-signals.md](v2-signals.md)

- R19 class per signal; every free-text signal is `Identity` (the three closed-vocabulary
  `Text` signals are a named exception, its Open 9); balance is `Identity`.
- R18 two built-in-only frame classes with no grant path.
- R32 source on every value; accept set per subscriber; default game only.
- R23 no plugin-written families in 2.x.
- Delivery after the provider's lock is released; a subscriber panic does not reach the
  provider (T13).
- The catalogue is fixed in the host, so a grant never points at an id that is not there.

[v2-plugin-host.md](v2-plugin-host.md)

- R1, R2, R3, R4, R5 capability-only access, built-in-only capabilities, identity by name,
  budgets, storage rules.
- R10, R11, R12 reserved ids, grants keyed by id and hash for tier 3, tier shown in the UI.
- R25 (first half), R28 origin type with no public constructor; presses in the audit list.
- R22, R24 manifest refusals for inputs; R17 `net` entries are names.
- R16 the address-class check, for P5; R6, R7, R8, R9 pinning, update diff, version floor,
  no shared path with the app updater.
- States `failed`, `waiting(reason)`, `unavailable`; pausing a provider keeps `USER.cfg`
  handling as today (T13, T15).
- The audit list holds ids and counts, never values, and is what diagnostics include.
- The crate-lint test and the three edits per new crate (T16).

[v2-telemetry-plugin.md](v2-telemetry-plugin.md)

- The plugin masks; the bus only checks class against grant.
- `TriggerGate` stays behind `ActionService`; `triggers_active` is no longer a caller argument.
- R32 (second half) a press needs a game source; mock and replay never reach a game.
- Never retry a press; report unknown outcome; drop inputs while not running (R26).
- A heartbeat or equivalent so a dead worker thread becomes `failed`, not silence.
- Goldens from the mock only; no recording of a real session in the repo.

[v2-bridge-and-mcp-plugins.md](v2-bridge-and-mcp-plugins.md)

- R13 the guard stays on every route; 1.x routes and bytes unchanged.
- R14, R15 `/v2` token and scope rules; the action scope is apart and off by default.
- R18 the 1.x frame is served on the 1.x routes only.
- R20, R21 no bus and no action in any MCP tool in 2.0; session-only switch; new token per
  start; `starorg-mcp` links nothing new.
- R30 one request, one press on any action route.
- The switch that closes the 1.x routes is one a 1.x build also honours (T14).
- `owned_by` and the 1.x frame's identity fields are stated as existing exposure.

[v2-devices-and-bindings.md](v2-devices-and-bindings.md)

- R33 host-owned handles, match by vendor, product, interface and usage page, bounded reads,
  rate caps, close on stop.
- R34 the never-send list, checked for every tier.
- R29 two closed binding kinds; R31 import rules; R27 confirmation on `DANGEROUS` from any
  input.
- R25 (second half), R26 host-observed report behind every input event; one event, one
  press; rate limit; no queue across states.
- `kind = device` gets no signals; the binding engine feeds values.
- Outputs go to "game not running" and devices get the reset on stop, failure and exit.

[v2-content-packs.md](v2-content-packs.md)

- R35 a pack is data with no capability: container limits, allowed names, no link or nested
  archive, sounds through the own-sound check only, looks and panels as text for the
  designer's parser; install by preview token into `packs/` only, no setting or gate changed;
  SHA-256 on every read; ids only in diagnostics; pack bytes never served to LAN view or the
  overlay.

[mcp-cockpit-designs.md](mcp-cockpit-designs.md) (2.1)

- R36 the assistant drafts, the player saves: a switch of its own, off by default; drafts read as
  imports; only the round the player saw is saved; the version before a Replace is kept.

[mining-auto-read.md](mining-auto-read.md) (2.3)

- R37 `screen` is never granted to a third-party plugin and, until the built-in reader is
  agreed, to no plugin; the reader's switch is off by default with a visible mark, reads only
  the game window while it is in front, and no picture leaves the reader.

[private-patch-repos.md](private-patch-repos.md) (2.3)

- R38 the access token in the token store only, sent to `api.github.com` only by a transport bound
  to its repository, no redirect followed, fine-grained tokens only, redacted everywhere, no request
  for a private repo without it, deleted before the repo is removed.

[v2-virpil-leds.md](v2-virpil-leds.md)

- The driver's command allowlist: identity read, LED frames, reset. Nothing else is encoded.
- The encoder property test against the never-send pattern (T12).
- Identity replies parsed with length checks; unknown families shown by address.
- No `net`, no `signals`, no inputs in the first cut.
- Test bytes are recorded by us from our own devices; no vendor data files.

## Tasks

P0 produces documents and a checklist. No code.

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| TM1 | S | none | Owner reads this model; answers Open 1 to 6 or accepts the assumptions | Answers recorded in the umbrella's section 10 |
| TM2 | S | TM1 | Decision notes in `docs/decisions/` for: origin built by the host, class per field, never-send list, no third-party loopback | Notes exist, linked from the docs indexes |
| TM3 | M | sibling drafts | Cross-check: every rule under "Rules each other spec must contain" appears in its owner. A first pass was done with the drafts (2026-12-22): each sibling now names its rules by id; the P4 and P5 rules are stated as carried, not designed | A table of rule id to spec line, added to this file's Build status |
| TM4 | M | TM3 | Cross-check: every "Check" above appears in the owner's "Tests and gates" with a test name | Same table, test-name column filled |
| TM5 | S | TM1 | Outline for [privacy](../../privacy.md): one section per capability, existing exposure (1.x frame, `owned_by`) named | Outline reviewed by the owner |
| TM6 | S | none | Requirements for research R2 (engine choice) taken from T1 and T5: no ambient capabilities, fuel or time budget, memory cap, host-opened sockets | List handed to R2; R2's report answers each |
| TM7 | S | P2, P3, P4, P5 each | Gate review before each phase ships: walk the "What 2.0 must enforce" table for that column | A dated line per phase in Build status; no phase ships with an unchecked row |
| TM8 | M | before P5 | Second pass on T1, T2, T5 with the chosen engine and distribution model; add threats found | This file updated; `status` stays `draft` until then |

## Tests and gates

- P0 changes only documents. Gates that apply: the docs rules in AGENTS.md (kebab-case names,
  generated frontmatter, plain links, both indexes updated when this file is added).
- This spec owns no code tests. It owns the list: the checks under each threat are the
  minimum set, and TM4 ties each to a named test in a sibling spec.
- When built, the full AGENTS.md gate list applies to each phase, including the Store clippy
  and test line and `cargo deny` for any HID or WebAssembly dependency.
- Golden: only what proves "unchanged": bridge route bytes, the MCP tool list, relay and LAN
  view frames. Goldens come from the mock, never from a recording of a real session.
- Canary: one synthetic handle and one synthetic ship name, set in every mock field that can
  carry text, searched for in every non-identity output. Synthetic values only.
- Hardware checks (flash report never seen on the wire, reset on stop) are `#[ignore]` and
  manual, as install-dependent tests are.

## Docs to update when built

- [privacy](../../privacy.md): a section per capability; the audit list; the rule that a
  third-party plugin's network use is its author's; the existing exposure named in T6.
- [user-guide](../../user-guide.md): the Plugins list, tiers, what a grant prompt means.
- [linux](../../linux.md): the udev rule the user copies; the app installs none.
- [windows](../../windows.md) and the Windows test checklist: HID from the packaged app; the
  redirected data folder for plugin files.
- [mcp](../../mcp.md): no live tools and no actions; `owned_by` serves character names.
- [telemetry-bridge](../../telemetry-bridge.md): the 1.x routes carry ship name and shard
  with no token; how to switch them off.
- Release notes: profile schema 4 and going back to 1.x (T14); any new `[enhance]`-style
  compatibility line the release rules need.

## Open

Each is designed under the stated assumption. None is decided here.

1. **Signing for third-party plugins** (umbrella open 6). Assumed: content-hash pinning is
   the floor. Recommendation: also require a minisign signature for anything a plugin repo
   lists, with the author's key pinned at first install; hash-only stays for a file the user
   loads by hand.
2. **Identity fields on the unauthenticated 1.x routes** (umbrella open 7 and 10). Assumed:
   kept as in 1.x for 2.0, switchable off, `/v2` in P4. Recommendation: keep, and name the
   fields in privacy and in the bridge's settings text in 2.0.
3. **`owned_by` and character names over MCP** (umbrella open 11). Assumed: left as it is.
   Recommendation: leave in 2.0 and document; add a grant when live tools are designed (P6).
4. **Third-party input drivers** (umbrella section 6). Assumed: first-party only.
   Recommendation: keep that through P5. A later answer is declarative decode: the manifest
   maps report bits to buttons and the host raises the event, so no plugin code sits between
   the hardware and the press.
5. **Dangerous-action confirmation from hardware** (umbrella open 5). Assumed: no; the
   confirmation stays on screen. Recommendation: keep; a chord is cheap for a faked driver to
   produce.
6. **Distribution for third parties** (umbrella open 4). Assumed: plugin repos on the
   patch-repo model, so T2 follows that trust flow. Recommendation: that model, no curated
   list until signing is settled.
7. **Store policy for WebAssembly plugins, and HID from the package** (umbrella **Verify**).
   Assumed: tier 3 is `unavailable` in the Store build until checked. **2026-12-25 (owner):** for
   2.3 the sandbox is on in the Store build, with a constant to turn it off
   ([plugin sandbox](plugin-sandbox.md), section 15 and Open 2); no certification answer exists yet. Recommendation: check
   before P5 design freezes; test HID in research task R1.
8. **Profile schema 4 read by a 1.x build** (new, T14). Read from the code in
   [v2-devices-and-bindings.md](v2-devices-and-bindings.md) section 8; not run. Recommendation:
   test a 1.x build against a schema 4 profile before P3, and write the release note from the
   result.
9. **Does the audit list record refused network targets by name?** (new, T5). A name can
   itself be telling. Recommendation: record the plugin id, the refusal class and a count;
   show the name in the app only, never in diagnostics.
