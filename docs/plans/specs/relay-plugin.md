---
title: "Relay plugin (2.3): the telemetry relay leaves the app"
tags: [docs, plans, specs]
status: active
updated: 2026-12-31
---

# Relay plugin (2.3): the telemetry relay leaves the app

The telemetry relay stops being a built-in plugin in 2.3 (owner, 2026-12-25). It becomes a
WebAssembly plugin in its own repository, installed from GitHub, running in
[the plugin sandbox](plugin-sandbox.md). The five team parts (party, fleet, my squad, called
target, need help; [party and fleet](relay-party-fleet.md), [squads](relay-squads.md)) stay in
the app and stay empty until the plugin is installed. Both sides are built (2026-12-30) and tested
together ([as built](plugin-sandbox.md#2215-as-built-the-relay-in-its-slot-s9c-s10r-s11-to-s14-s18-s19-2026-12-30));
no shipped build has it and nothing exists on GitHub yet.

"Checked" and "research" are used as in the sandbox spec: file and line means read in this
worktree on 2026-12-25; everything about GitHub, the Store, versions and licences of other
projects is research of the same day and was not repeated.

**Brought up to date on 2026-12-28** against `origin/main` at `6cb41160`: every count and line
below was read again, and what came after the first draft is placed: room ids and close 4409,
the room check, the question before rejoining and the leave clock, squads. It also closes a hole
in the migration (section 6, "Going back to 2.1 or 2.2"). A second, independent pass the same
day is worked in (sandbox spec, header).

**2026-12-30: the default changed ahead of the plugin** (owner). `relay` is out of `default` in
`app/src-tauri/Cargo.toml`: a shipped build has no relay row, no page and no request, and leaves
`[relay]`, the keyring entries and the signed-out marks as they are. The code is still there behind
`--features relay`, and CI tests it. The plugin is not built, and neither is the note at the first
start (section "At the first start of 2.3"): until then the app does not tell a 2.2 user that
sharing stopped; the user guide and the release notes do.

## 1. The cut

Cut at the data and consent boundary.

| The app keeps | The plugin gets |
|---|---|
| The live-game gate and the stream session check | The relay protocol state machine (hello, welcome, lobby, frames, heartbeat, backoff) |
| The group allowlist and the filter | PKCE, the code exchange, token renewal |
| The player's own life state | The room picture (`Book`) that becomes the team, squads included |
| Start and Stop sharing with their consent; See my team | - |
| Address, room, name and group settings; the join link and its confirm dialog | - |
| Secret storage, the browser, the loopback callback, every socket | - |
| The Need help press, its rate limit and why the key cannot call | Resending a call after a reconnect |
| The session: "Reconnect to the last room?", "Reconnect by myself", the leave clock after the game closed | - |
| The room check (`GET /rooms`, `GET /healthz`) and what its answer means | - |
| Reading the room id off the socket and storing it; the lock after a final close (1008, 4401, 4402, 4403, 4409, 4410) | Sending the room id it was given in `hello`; not reopening after a final close (the host refuses anyway) |
| The validated team with its squads, and the five parts | - |

**What stays compiled into the app.** The owner's decision says all relay networking, sign-in and
sharing code leaves the app. A sandboxed plugin has no socket, browser or keyring, so that is met
for the relay protocol, the token logic and the room picture, and not for the rest (Open 1). A
reader of the 2.3 program still finds:

- a WebSocket client, a POST and a GET client and the loopback callback (`starorg-plugin-net`),
  with the libraries they use today;
- the paths `/ws`, `/auth/login`, `/auth/exchange`, `/auth/refresh`, `/rooms` and `/healthz`;
- the group filter, Start and Stop sharing, the join link, the check and display of a stored
  token, the secret store;
- the session and the room check with the parser of the room list (sandbox spec, Open 8).

With no plugin installed the app opens no socket and no listener for the relay, sends it nothing,
asks no "Reconnect?" question, and does not open the keyring for it, except when the user presses "Remove saved relay sign-in".
The test is `no_plugin_no_relay` (S19).

The plugin's interface is the events and actions of the sandbox spec, section 4. It never sees a
raw frame, a signal, `Game.log`, a file or a socket.

## 2. Repositories

| Repository | Visibility | Holds |
|---|---|---|
| `voidput/starorg-codex-relay-dev` | private | Development: full history, plans, unfinished branches |
| `voidput/starorg-codex-relay` | public | A snapshot per release, the release workflow, releases, issues |
| `voidput/starorg-codex-plugins` | public | The index the app reads: `index.json` with versions, hashes and the stop list |

The names are proposals. **Not verified**: that they are free. Nothing was created.

Layout of the source (both repositories, minus what is not exported):

```text
starorg-codex-relay/
  plugin.toml                  id tools.starorg.relay, version, api "1", min_app "2.3.0", capabilities
  Cargo.toml                   workspace; exact toolchain pin; target wasm32-unknown-unknown
  crates/
    relay-core/                all logic, no unsafe, no I/O: protocol, machine, team, signin, token
    relay-guest/               the four exports and nothing else; the only crate with unsafe
    relay-mock-host/           native: feeds events, records actions, a fake relay over channels
  xtask/                       build the wasm, pack the .scplugin, check the package limits
  abi/wasm-v1/                 golden fixtures with SHA256SUMS and the app commit they were copied from
  tests/                       protocol and timing cases on the mock host
  LICENSE                      MIT, "Copyright (c) 2026 StarOrg Tools"
  THIRD_PARTY_NOTICES.md       generated from this repository's lock file
  README.md  CONTRIBUTING.md  SECURITY.md  CHANGELOG.md
  .github/workflows/ci.yml
  .github/workflows/release.yml      public side only
  .github/workflows/mirror.yml       private side only, not exported
  export.allow                       private side only: the paths that go public
  docs/plans/                        private side only
```

- `relay-guest` needs `unsafe` for the exported functions and raw memory blocks. It holds no
  logic; `relay-core` forbids `unsafe`.
- The plugin's version starts at `2.0.0` (the built-in was `1.0.0`,
  `app/src-tauri/src/plugins/relay/plugin.toml:9`): a different runtime, and the version floor
  of the app then never meets a lower number.
- Licence: MIT, same copyright line as the app (`LICENSE`; `Cargo.toml:11`). All commits to the
  relay code have one author (research), so nobody else has to agree to the move.

- Nothing here depends on a crate of the app. The few text rules both sides need are copied from
  `starorg-share`. How the plugin gets into the app's tests, and how drift of the fixtures is
  found, is in the sandbox spec, section 17, "How the two repositories meet".

## 3. What moves, file by file

Line counts are from `wc -l` in this worktree on 2026-12-28 (`372ec381`).

**`crates/starorg-relay` (deleted in S16 of the sandbox spec)**

| File | Lines | Goes to |
|---|---|---|
| `groups.rs` | 183 | app: `crates/starorg-share` |
| `filter.rs` | 623 | app: `crates/starorg-share` |
| `link.rs` | 347 | app: `crates/starorg-share` (the link scheme constant with it) |
| `addr.rs` | 221 | app: `crates/starorg-share` |
| `lib.rs` label rules | 124 | app: `crates/starorg-share` |
| `secret.rs` | 285 | split: the invite type, and the client token's shape check and claims (for display and for a pasted token), to `starorg-share`; the plugin has its own token type |
| `protocol.rs` | 448 | plugin: `relay-core`, with `room_id` in `hello` and `welcome` |
| `publisher.rs` | 2950 | plugin: `relay-core`, reshaped from one Tokio task into one function, event in and actions out, with the final stop on 4409. The socket code (`Link`, connect, TLS, ping) goes to the app's `starorg-plugin-net`, `clean_reason` to `starorg-share` |
| `team.rs`, `team/tests.rs` | 1628, 881 | plugin: `Book` and the wire parsing, the `squads` topic with it (`SquadData`, `HeldSquad`, `Seat`, `squads_at`). App: the output types (`Team`, `Member`, `Squad`, `SquadType`) and text rules (`squad_name`) in `starorg-share` (moved in S6), the validating rebuild from `wasm::TeamInput` in `starorg-plugin-host` (`team_input.rs`); the plugin copies the text rules |
| `rooms.rs` | 372 | split: `RoomId`, `MyRoom`, `MyRooms`, `parse_rooms`, the 4409 code and text and the limits to `starorg-share`; `my_rooms()` (the GET) to `starorg-plugin-net`; `WelcomeRoom` to `starorg-share` too, for the host's read of the id (the plugin has its own `welcome` type) |
| `signin.rs` | 944 | split: PKCE and what to do with an exchange or refresh answer to the plugin; the two POSTs themselves, the agent, `answers()` (`GET /healthz`) and the loopback listener to the app's `starorg-plugin-net` (the plugin only asks through `http_post`) |
| `tests/publisher_ws.rs` | 547 | plugin, on the mock host (13 tests). The app keeps an in-process test relay for S13 |

The plugin's clock: `team.rs:42` takes Tokio's `Instant`. In the plugin every time is a number
from the event (sandbox spec, section 4).

**App backend**

| File | Lines | What happens |
|---|---|---|
| `app/src-tauri/src/relay.rs` | 3700 (about 3760 with `local/2.3`) | Split, then deleted. Kept as generic host code in the slot: the never-sent list and the Game.log view, the signed-out marks (as a migration reader), the coalesced Activity lines, own life state, the feed gate, need help and its reasons, the settings rules, the join link. Publisher driving, renewal and the exchange go to the plugin. The secret cache is replaced by the host's secret store |
| `app/src-tauri/src/relay/session.rs` | 957 | Moves whole into the slot as host code (S19): launch settle, the question, the leave clock, the mask, the room check, the room id store. Nothing of it goes to the plugin |
| `app/src-tauri/src/relay/tests.rs`, `tests_off.rs`, `tests/team.rs` | 3303, 398, 420 | Ported to the slot with a scripted guest, case by case, in task S18a with a table of old and new names |
| `app/src-tauri/src/relay/tests_session.rs`, `tests_rooms.rs` | 539, 329 | Ported in S18b |
| `app/src-tauri/src/plugins/relay/` | 221 + 26 + 1159 | Deleted. The canary tests move to the slot's tests (S18a). The stub keeps `party = "first"` |
| `app/src-tauri/src/contract/relay.rs`, `real/relay.rs`, `tests_relay.rs`, `mock_relay.rs` | 753, 17, 598, 104 | The 14 commands become slot commands over host facts (S10), `relay_answer` and the ask event among them; `relay_team` keeps its name for the three windows that read it. The made-up team for previews stays |
| `app/src-tauri/src/telemetry.rs` | - | `RelayFeed` (`:118-131`) is renamed and hands the slot filtered values |
| `app/src-tauri/src/deeplink.rs` | 743 | Stays. A relay link with no plugin installed says which plugin it needs (S10) |
| `app/src-tauri/src/tokens.rs` | 966 | Stays; gains the plugin secret space (hashed names, after `Slot::PatchRepo`) and the removal action |
| `app/src-tauri/Cargo.toml` | - | The `relay` feature goes (`:161`, `:178`); `relay-plugin` joins `default` |
| `Cargo.toml`, `release-please-config.json:61`, `crates/starorg-cli/tests/no_http.rs:13`, `.github/workflows/ci.yml:122` | - | `starorg-relay` out; `starorg-share`, `starorg-plugin-wasm`, `starorg-plugin-net` in |

Unchanged: `crates/starorg-telemetry/src/life.rs`, `crates/starorg-telemetry/data/alerts.team.json`,
`app/src-tauri/src/overlay/panels.rs` (the per-source Teammates switch),
`app/src-tauri/src/designer/panel_overlay.rs` (it reads the host's team).

**Window**

| Stays | Goes or becomes generic |
|---|---|
| The five parts and their pieces (`components/designer/elements/PartyElement`, `SquadElement`, `TeamBar`, `TeamHead`, `TeamLamp`, `TeamMember`, `TeamStar`), `team.css`, `lib/designer/team.ts`, the built-in team panels and designs (`lib/designer/builtins/{panels,designs}/team.ts`), `panelOverlay.ts`, `overlaySources.ts`, `stores/team.svelte.ts` | `RelayWizard`, `RelayPluginRow`, `relaywizard.ts`, `relayplugin.ts`, `contract/mock-relay.ts`, `settings/plugins/RelayPluginPage.svelte` |
| `RelayJoinDialog`, `RelayStartDialog` and `telemetry/RelayAskNotice.svelte` (the reconnect question and the leave clock), as host dialogs | `RelayPanel`, `RelayIndicator`, `RelayDrawer`, `lib/relay.ts`, `contract/relay.ts`, `stores/relay.svelte.ts`: rewritten as the slot's page over host facts, at its three places (sandbox spec, section 11) |
| `partConditions.ts` and `stores/partNeeds.svelte.ts`, reading the slot's facts in place of the relay status | The relay branches in `settings/plugins/PluginHead.svelte` (`:12`, `:48-51`) and `PluginPage.svelte` (`:53`), and the "off while sharing" confirm in `stores/pluginSwitch.svelte.ts` |
| `telemetry/SideDrawer.svelte` and `stores/telePanels.svelte.ts`; `DRAWER_WIDTH` and `drawerMode` move out of `lib/relay.ts` first | The setup step `components/wizard/extras.ts` (`:16`, `:39`): the relay is named as a plugin to install later |

Others that name the relay and are edited, not moved (read on 12-28; 32 files outside the relay
UI, of which 5 say where data goes):

- **Say where data goes**, and read one generic "sharing to `<host>`" fact afterwards:
  `screens/TelemetryScreen.svelte`, `settings/OnlineCategory.svelte`, `settings/SettingsRail.svelte`,
  `telemetry/displays/DisplaySettings.svelte`, `screens/SharePage.svelte`, with the helpers
  `lib/telemetry.ts` (`liveNote`) and `lib/displayAutoOpen.ts` (`backgroundNote`).
- **Routing and words keyed on the relay id or `share-relay`**: `lib/nav.ts`, `liveRoom.ts`,
  `share.ts`, `cockpitOff.ts`, `settings.ts`, `whatsNew.ts`, `plugins.ts` (`RELAY_PLUGIN`),
  `stores/shareState.svelte.ts`, `shell/Sidebar.svelte`, `shell/CommandPalette.svelte`,
  `settings/SettingsSearchResults.svelte`, `screens/SettingsScreen.svelte`, `App.svelte`.
- **Contract plumbing**: `lib/contract/{client,mock,mock-plugins,types,samples.check}.ts`,
  `samples.gen.json`, `remote/transport.ts` (`onRelay`, `onRelayLink`),
  `components/designer/ArrangeLayer.svelte`.
- **Tests** (S11): `app/tests/{relay,relaydrawer,relayoff,relayplugin,relayui,relaywizard}.test.ts`
  are ported or listed as gone; `designerteam`, `partconditions`, `liveroom`, `pluginoff`,
  `plugins`, `setup-plugins`, `settings`, `nav`, `quicksettings`, `displayautoopen`,
  `designerpaneloverlay`, `gameoverlayarrange`, `cockpit`, `display`, `lanpair` and `telemetry`
  are edited.

## 4. Private source and public mirror

"Mirror" here means: the tag is copied and the release is made from it on the public side. One
approval click by the owner stays, on purpose. Releases are not copied, and nothing is copied
between releases (Open 2).

Private side, on a release tag

1. Tests, a secret scan, and a check that no path outside `export.allow` is staged.
2. Export the allowed paths as **one snapshot commit** to the public repository, then push the
   same tag there. One direction only.
3. Credential: an SSH deploy key with write access to the public repository only, stored as a
   secret of the private repository, with GitHub's host keys written into the workflow. This is
   the owner's existing pattern for publishing built docs (research).

Never crosses: private history and commit messages, unfinished branches, issues, `docs/plans/`,
recordings and any real player data, `.env`, keys, internal host names, `mirror.yml`.

Public side

- Issues are open there, with private vulnerability reports. Pull requests are taken as
  proposals: applied in the private repository with credit, closed on the mirror.
  `CONTRIBUTING.md` says so, because the next snapshot would overwrite a merge.
- Tags `v*` cannot be moved or deleted; immutable releases are on.

**Not verified**: that a tag pushed with a deploy key starts a workflow in the public
repository. Test it on a throwaway repository first. Fallback: the owner starts the release
workflow by hand.

**As built (2026-12-31).** `export.allow` names single files, no folders and no patterns, so a new
file stays private until it is added there; the app's fixtures go by their `SHA256SUMS`.
`export_test.sh` plants files that nobody listed and runs before every export. The log names what
was not exported.

## 5. Build and signing

In the public repository, `release.yml`, on a `v*` tag:

1. Build `relay-guest` for `wasm32-unknown-unknown` with the pinned toolchain; run the tests on
   the mock host.
2. `xtask pack`: `tools.starorg.relay-<version>.scplugin` with `plugin.toml`, `plugin.wasm`,
   `LICENSE`, `THIRD_PARTY_NOTICES.md`; check the limits (8 MiB, `plugin.wasm` 4 MiB).
3. Attest, then sign in a `release` environment (tags `v*` only, the owner as required
   reviewer) with the **plugin** key, the version bound into the signature. The key is a secret
   of that environment and exists nowhere in the private repository.
   The signed statement (sandbox spec, section 13) is made by a second job in the same
   environment, started by hand, only to raise the minimum version or to lift a block.
4. Publish the release with the repository's own token: the package and its `.sig`.
5. A pull request to the index repository that adds the version to the plugin's `entry.toml`:
   version, `min_app`, URL, SHA-256, size and key id; `index.json` is generated from it; merged
   by the owner. The app does not use the URL: it builds the download address itself (sandbox
   spec, section 13).

Why on the public side: anyone can match the binary to public source; the private repository
never holds the signing key; no token that can write releases in another repository exists. It
is also how the app itself is released (`docs/updates.md`, "Signing setup").

**As built (2026-12-31).** `release.yml` checks each signature (package and statement) with
`verify.mjs` against `.github/signer/plugin-keys.pub`, before anything is published: the file, the
key, the trusted comment and, for the package, the version. That file is empty until R5 makes the
main key and the spare, and the release stops until it has them. They must be the same two the
app has compiled in.

**Residual.** The key and the index both sit behind the owner's one GitHub account. A takeover of
it gives a signed package and its index entry (sandbox spec, section 12 and Open 7). The account
therefore needs two-factor sign-in with a hardware key before the first release (R5).

Keys: a new minisign pair plus a spare, both public halves compiled into the app (sandbox spec,
section 12). **Not verified**: that the package fits the limits; nothing was built.

## 6. Migration of 2.0 to 2.2 users

Saved state today (checked 12-28): `[relay]` in `config.toml` with `plugin`, `enabled`, `consent`,
`was_on`, `address`, `room`, `member_name`, `team`, `[relay.groups]` and, since 2.1, `room_id`,
`on_start` (ask or reconnect), `leave_after_min` and `resume` (what was on when the app left the
room: sharing, See my team)
(`crates/starorg-core/src/config.rs:522-583`, `:588-644`); the keyring entries for the token and
the room door, each naming its relay (`app/src-tauri/src/tokens.rs`); the signed-out marks, two
files: `data/relay-signed-out.json` and `<token_dir>/relay-signed-out.json`
(`app/src-tauri/src/relay.rs:392-541`, `:556-560`).

**At the first start of 2.3**

- 2.3 has its own table, **`[relay_plugin]`**, for everything the slot owns: its switch,
  `sharing`, `consent`, See my team, address, room, room id, name, groups, `on_start`,
  `leave_after_min`, `resume` and `migrated` (the note was shown, the import question answered). Consent 3 is written only
  there: the sender is now code the user installs, so the 2.0 answer does not count.
- To `[relay]` 2.3 writes one thing: when `enabled` or `team` is on **or `resume` is not empty**,
  `enabled` and `team` go off, `consent` goes to 0, `resume` is emptied, and `was_on` is set when
  `enabled` was on (not for See my team alone). `was_on` is left set on purpose, so that a later
  start of 2.0 to 2.2 says why sharing is off: they show "sharing was on before the update" from
  it while sharing is off (readers `relay.rs:2629`, `:2734`, `app/src/lib/relay.ts:499-500`; the
  1.x writer is `settle_update`, `relay.rs:1382-1400`). It looks at every start, so a trip back to 2.2 is settled too.
  It **never** writes `enabled = true`, a consent or a `resume` there. The reason: 2.0 to 2.2
  share when `enabled` is true and `consent` is 2 **or higher** (`config.rs:646-653`), so a
  consent 3 in `[relay]` would start the old built-in sender after a downgrade without a question.
- The address, room, name and groups in `[relay]`, the keyring entries and the marks stay as they
  are. Going back to one of 2.0 to 2.2 still works, with sharing off.
- `Config::save` keeps `[relay]` and `[mcp]` from disk, so that an old copy in memory cannot
  switch sharing back on (`config.rs:65-97`, the list at `:83`). `[relay_plugin]` joins that list and changes only
  through its own function.
- Tests (S12): a config written by 2.3 after Start sharing gives `sharing() == false` when read by
  the 2.2 `RelayPrefs`; `downgrade_never_rejoins` (below); a stale `Config::save` leaves
  `[relay_plugin]` alone.
- Nothing is requested from GitHub by this step.

**Going back to 2.1 or 2.2 (found 12-28).** The first draft cleared only `enabled`, `team` and
`consent`. That is not enough since 2.1: at launch, with `on_start = "reconnect"` and something set in
`resume`, the built-in relay writes `enabled = true, consent = 2` by itself
(`app/src-tauri/src/relay/session.rs:269-273`, `restored` at `:887-897`), and `resume` is left
behind whenever the app left the room by the game-closed clock (`leave_room`, `:832-843`). So:
a 2.2 user with "Reconnect by myself" whose room was left by the clock updates to 2.3 (`enabled`
and `team` are already off, the first draft's settle writes nothing), later starts 2.2 again,
and 2.2 shares at launch with no question; the token is still in the keyring. With "Ask" the
same file gives a "Reconnect?" question, one click from sharing, which is not the Start sharing
question either. Hence the settle above empties `resume` and is triggered by it. The test
`downgrade_never_rejoins` runs a frozen, test-only copy of the 2.1 launch decision on a file 2.3
has settled and expects no start and no question (the built-in code itself is deleted in S16;
fixture and rows in the sandbox spec, S12). The path needs more than the two keys: the relay
plugin switch on, an address that parses and a room; with only See my team in `resume` the app
joins as a viewer, also unasked. `settle_runs_at_every_start` covers 2.2 state written again
after the first 2.3 settle. `on_start` is left as the user
set it: with nothing in `resume` it does nothing.

**What the user sees**

- Someone who never set up the relay: one new row in Plugins, "Telemetry relay: not installed",
  with Install. Nothing else.
- Someone who had it set up, which means `[relay]` holds an address (not only `enabled` or
  `team`: after a launch in the default mode 2.2 leaves both off): once, a note: "The telemetry
  relay is now a plugin you install. Sharing is off. Your relay address and room are kept." with
  **Install** and **Not now**. Shown once (`migrated`). The five team parts read "Needs the
  Telemetry relay plugin".
- Install shows what the plugin may do, that the app will ask GitHub at start and every 6 hours
  whether StarOrg has stopped the plugin, and that this cannot be switched off separately.
- After install: "Use your saved relay settings?", asked once and never when `[relay_plugin]`
  already holds an address (a reinstall keeps what 2.3 saved and asks nothing). Yes copies address, room, room id, name, groups,
  `on_start` and `leave_after_min` into `[relay_plugin]`, **never `resume`** (the first join of
  installed code is the user's press), and moves the token and the door into the plugin's secret
  space, the token under the relay its own record names and the door under its record's relay
  and room, which need not be the address in `[relay]`; a record that does not parse is not
  imported;
  **unless that relay is marked signed out**; an unreadable marks file counts as every relay
  signed out. The old keyring entries and files are then deleted. If one cannot be deleted, a mark
  for that relay is written and the row says the old sign-in is still in the keyring.
- Then the plugin switch, and **Start sharing** with its question again (consent 3). See my team
  is switched on again by the user.

**Someone who never installs the plugin** still has a bearer token and a room password in the
keyring and no Sign out button. So the row has a host action, "Remove saved relay sign-in",
which first writes the every-relay mark into both marks files, then deletes both entries, the
fallback files and `room_id` in `[relay]`. The marks are **kept**: they exist for a keyring that
refuses or loses a delete (`forget_token`, `relay.rs:1747-1754`), and 2.2 clears a mark at the
next sign-in. It needs no plugin and removes the old entries and the plugin's secret space
alike. It is offered when a `[relay]` table exists with any key (an emptied table is removed,
so a table means something was set); the keyring is not opened to find out. Residual: a token
in the keyring with no `[relay]` table at all is not found.

**Join links** (`starorg-codex://relay/join?v=1`) keep opening the app. With the plugin missing
the dialog says the link needs the Telemetry relay plugin and offers Install; the pending link
is kept for its 10 minutes. Nothing in `deeplink.rs` changed for the relay since the first draft.

## 7. Off switch

The owner must be able to turn the relay off, also on PCs that already have it.

| Lever | Reaches | Speed |
|---|---|---|
| `blocked` entry in the index | Every 2.3 install that can reach GitHub | Within about 6 h while running, or at the next start (proposal) |
| The 7-day rule | Installs that cannot read the list | 7 days |
| Removing the release assets and yanking the versions | New installs | At once |
| An app release with the block compiled in | Installs that update | Per update |
| Turning off a relay server the owner runs | Its users | At once. **Not verified**: whether the owner runs one |

A stop cannot

- reach **2.0.x to 2.2**, where the relay is compiled in and no stop list exists. Only an app
  update helps, and "Check for updates" is off by default (`docs/updates.md`);
- reach an offline PC before the 7 days end;
- reach changed builds or forks (the code is MIT);
- switch off relay servers other people run;
- take back data already shared.

**The server cannot single out the plugin today.** The hello carries no client name or version
(`crates/starorg-relay/src/protocol.rs:216-247`; `room_id` is the only field added since), and the server lets a client without an
`Origin` header through (`sc-tel-relay` at `e34a185`, `src/lib.rs:973-978`). So that lever is all
or nothing: it also ends the relay's own web page. A `client` field in the hello would change
that; it is a change to the relay and its protocol, outside this branch.

**Who can undo a stop.** A block stays on a PC that has seen it until a signed statement lifts it
(sandbox spec, section 14). Someone who takes over the index repository can hide a new block from
PCs that have not seen it yet; then the app release with the block compiled in is the lever.

The owner decided against a stop list for the built-in relay in 2.1 (2026-12-25), so 2.0.x to 2.2
are stopped only by an app update.

## 8. What is lost for users

- After the update the relay is not there until it is installed, and sharing is off for everyone.
- Install needs GitHub. A PC that cannot reach it cannot install in 2.3.
- With the plugin installed the app asks GitHub at start and every 6 hours, whether or not
  "Check for updates" is on. GitHub sees the IP address and the app's name and version.
- A relay on a network without internet stops connecting after 7 days without a stop-list read.
- A relay at a private or loopback address needs one extra confirm.
- The five-step setup wizard (`relaywizard.ts:17`) is gone; one page opens at the first missing
  item. The app's first-run setup no longer sets the relay up; it names the plugin.
- After an update of the plugin, a block that was lifted, or a reinstall, sharing and See my
  team are off until the user starts them again.
- Turning a group off, or changing the room or the name, reconnects, and with See my team on the
  team is empty for a moment. In 2.0 a group turned off did stop the publisher as well.
- A relay whose name changes from a public to a private address asks again before it connects.
- Going back to one of 2.0 to 2.2 after "Use your saved relay settings" means signing in again there.
- The Store build may be without the plugin if certification refuses it (sandbox spec,
  section 15).
- Invented team data: the app can check that a team is safe to draw, not that it is true. This
  is the same trust as before in a relay and its room, now also in the plugin.

Not lost: every field sent, every privacy rule of party and fleet, the join links, the alerts,
the panels and designs.

## 9. Tasks in the relay repository

Local work only until the owner creates the repositories.

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| R1 | M | sandbox S2, S3 | Workspace, `relay-guest` with the four exports, `relay-mock-host`, the fixtures copy and its drift test. First step: the pure files with squads and `rooms.rs` pass `cargo check` for the target | Local tests here; a do-nothing plugin loads in the app's ignored engine test, by hand, through `STARORG_PLUGIN_WASM` |
| R2 | L | R1; copies text rules from sandbox S1 | `relay-core`: protocol, the state machine as one function, sign-in, renewal; `room_id` from `start` in `hello`, the cap from `welcome`, the final stop on 4402, 4409 and 4410 | The publisher's timing and stop cases, ported to the mock host one by one (33 unit and 13 socket tests today, five of them room-id cases), with the crate's PKCE, protocol and welcome tests (from signin 15, protocol 7) |
| R3 | L | R2 | The room picture with squads and the `team` action with its counters | The 21 team tests; a stuffed snapshot with a full squads topic gives a team inside the host's caps and message size; the deadline for large bodies is measured in the app's engine test, not here (sandbox spec, section 7) |
| R4 | S | R1, sandbox S4 | `xtask pack`, the limits, notices generation | The app's reader (S4) accepts the package, by hand, through `STARORG_RELAY_PLUGIN` |
| R5 | S | owner | Hardware-key two-factor sign-in on the account; repositories, rules, deploy key, the `release` environment, the key pair and the offline spare | A release from a test tag on a throwaway repository |
| R6 | S | R4, R5 | `mirror.yml`, `release.yml` with the statement job, the index entry, the first signed statement | The first signed release installs in a 2.3 build (S15) |

## 10. Open (recommended answer first)

**Owner's answers (2026-12-25):** the move is for 2.3; 2.1 and 2.2 keep the built-in relay. 1, accepted. 2, build and sign on the public side with the
owner's approval. 3, **no**: 2.1 gets no stop list, so 2.0.x to 2.2 can be stopped only by an app
update. The rest stands as recommended until the owner says otherwise.

1. **What stays in the app** (section 1): accept that the network client, the filter, the consent,
   the join link, the session and six relay-shaped paths stay compiled in. The sandbox gives no other way; the
   companion program that would was not chosen.
2. **What the mirror copies** (section 4): a source snapshot for each release, then a build and a
   signature on the public side with one approval click. Recommended because the signing key and
   any token that can write releases then never exist on the private side. Otherwise: build and
   sign privately and copy the finished release across with a cross-repository token, with no
   click.
3. **A stop for 2.0.x to 2.2** (section 7): was recommended for 2.1; answered no.
4. **Repository names** (section 2): as proposed.
5. **Plugin version**: `2.0.0`.
6. **Old keyring entries after the import**: delete them. Otherwise two copies of a bearer token
   stay on the PC.
7. **Session choices at the import (12-28)**: copy `on_start` and `leave_after_min`, never
   `resume`. Otherwise everyone starts at "Ask" again. See also the sandbox spec, Open 8 to 10.
