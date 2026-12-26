---
title: "Relay plugin (2.2): the telemetry relay leaves the app"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Relay plugin (2.2): the telemetry relay leaves the app

The telemetry relay stops being a built-in plugin in 2.2 (owner, 2026-12-25). It becomes a
WebAssembly plugin in its own repository, installed from GitHub, running in
[the plugin sandbox](plugin-sandbox.md). The party, fleet, called target and need-help panels
([party and fleet](relay-party-fleet.md)) stay in the app and stay empty until the plugin is
installed. Nothing here is built and nothing exists on GitHub yet.

"Checked" and "research" are used as in the sandbox spec: file and line means read in this
worktree on 2026-12-25; everything about GitHub, the Store, versions and licences of other
projects is research of the same day and was not repeated.

## 1. The cut

Cut at the data and consent boundary.

| The app keeps | The plugin gets |
|---|---|
| The live-game gate and the stream session check | The relay protocol state machine (hello, welcome, lobby, frames, heartbeat, backoff) |
| The group allowlist and the filter | PKCE, the code exchange, token renewal |
| The player's own life state | The room picture (`Book`) that becomes the team |
| Start and Stop sharing with their consent; See my team | - |
| Address, room, name and group settings; the join link and its confirm dialog | - |
| Secret storage, the browser, the loopback callback, every socket | - |
| The Need help press and its rate limit | Resending a call after a reconnect |
| The validated team and the four panels | - |

**What stays compiled into the app.** The owner's decision says all relay networking, sign-in and
sharing code leaves the app. A sandboxed plugin has no socket, browser or keyring, so that is met
for the relay protocol, the token logic and the room picture, and not for the rest (Open 1). A
reader of the 2.2 program still finds:

- a WebSocket client, a POST client and the loopback callback (`starorg-plugin-net`), with the
  libraries they use today;
- the paths `/ws`, `/auth/login`, `/auth/exchange` and `/auth/refresh`;
- the group filter, Start and Stop sharing, the join link, the check and display of a stored
  token, the secret store.

With no plugin installed the app opens no socket and no listener for the relay, sends it nothing,
and does not open the keyring for it, except when the user presses "Remove saved relay sign-in".
The test is `no_plugin_no_relay` (S9).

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
  plugin.toml                  id tools.starorg.relay, version, api "1", min_app "2.2.0", capabilities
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

Line counts are from `wc -l` in this worktree.

**`crates/starorg-relay` (deleted in S16 of the sandbox spec)**

| File | Lines | Goes to |
|---|---|---|
| `groups.rs` | 183 | app: `crates/starorg-share` |
| `filter.rs` | 594 | app: `crates/starorg-share` |
| `link.rs` | 347 | app: `crates/starorg-share` (the link scheme constant with it) |
| `addr.rs` | 221 | app: `crates/starorg-share` |
| `lib.rs` label rules | 122 | app: `crates/starorg-share` |
| `secret.rs` | 285 | split: the invite type, and the client token's shape check and claims (for display and for a pasted token), to `starorg-share`; the plugin has its own token type |
| `protocol.rs` | 413 | plugin: `relay-core` |
| `publisher.rs` | 2806 | plugin: `relay-core`, reshaped from one Tokio task into one function, event in and actions out. The socket code (`Link`, connect, TLS, ping) goes to the app's `starorg-plugin-net`, `clean_reason` to `starorg-share` |
| `team.rs`, `team/tests.rs` | 1234, 603 | plugin: `Book` and the wire parsing. App: the output types and text rules, as the validating input type in `starorg-share` |
| `signin.rs` | 891 | split: PKCE, exchange and refresh to the plugin; the loopback listener to the app's `starorg-plugin-net` |
| `tests/publisher_ws.rs` | 457 | plugin, on the mock host. The app keeps an in-process test relay for S13 |

The plugin's clock: `team.rs:24` takes Tokio's `Instant`. In the plugin every time is a number
from the event (sandbox spec, section 4).

**App backend**

| File | Lines | What happens |
|---|---|---|
| `app/src-tauri/src/relay.rs` | 3539 | Split, then deleted. Kept as generic host code in the slot: the never-sent list and the Game.log view, the signed-out marks (as a migration reader), the coalesced Activity lines, own life state, the feed gate, need help, the settings rules, the join link. Publisher driving, renewal and the exchange go to the plugin. The secret cache is replaced by the host's secret store |
| `app/src-tauri/src/relay/tests.rs`, `tests_off.rs` | 3302, 396 | Ported to the slot with a scripted guest, case by case, in task S18 with a table of old and new names |
| `app/src-tauri/src/plugins/relay/` | 221 + 25 + 1158 | Deleted. The canary tests move to the slot's tests (S18) |
| `app/src-tauri/src/contract/relay.rs`, `real/relay.rs` | 573, 17 | Replaced by the generic plugin-page commands plus the team commands. The made-up team for previews stays |
| `app/src-tauri/src/telemetry.rs` | - | `RelayFeed` (`:117-131`) is renamed and hands the slot filtered values |
| `app/src-tauri/src/deeplink.rs` | 704 | Stays. A relay link with no plugin installed says which plugin it needs (S10) |
| `app/src-tauri/src/tokens.rs` | 895 | Stays; gains the plugin secret space and the removal action |
| `app/src-tauri/Cargo.toml` | - | The `relay` feature goes (`:146`, `:163`); `relay-plugin` joins `default` |
| `Cargo.toml`, `release-please-config.json:61`, `crates/starorg-cli/tests/no_http.rs:13`, `.github/workflows/ci.yml:122` | - | `starorg-relay` out; `starorg-share`, `starorg-plugin-wasm`, `starorg-plugin-net` in |

Unchanged: `crates/starorg-telemetry/src/life.rs`, `crates/starorg-telemetry/data/alerts.team.json`,
`app/src-tauri/src/overlay/panels.rs` (the per-source Teammates switch).

**Window**

| Stays | Goes or becomes generic |
|---|---|
| The four parts and their pieces, `team.css`, `lib/designer/team.ts`, the built-in team panels and designs, `stores/team.svelte.ts` | `RelayPanel`, `RelayWizard`, `RelayPluginRow`, `RelayIndicator`, `RelayDrawer`, `lib/relay.ts`, `relaywizard.ts`, `relayplugin.ts`, `contract/relay.ts`, `contract/mock-relay.ts`, `stores/relay.svelte.ts` |
| `RelayJoinDialog` and `RelayStartDialog`, as host dialogs | About 20 further files that read the relay status to say where data goes (research count); they read one generic "sharing to `<host>`" fact |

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
5. A pull request to the index with version, URL, SHA-256 and size, merged by the owner.

Why on the public side: anyone can match the binary to public source; the private repository
never holds the signing key; no token that can write releases in another repository exists. It
is also how the app itself is released (`docs/updates.md`, "Signing setup").

**Residual.** The key and the index both sit behind the owner's one GitHub account. A takeover of
it gives a signed package and its index entry (sandbox spec, section 12 and Open 7). The account
therefore needs two-factor sign-in with a hardware key before the first release (R5).

Keys: a new minisign pair plus a spare, both public halves compiled into the app (sandbox spec,
section 12). **Not verified**: that the package fits the limits; nothing was built.

## 6. Migration of 2.0 and 2.1 users

Saved state today (checked): `[relay]` in `config.toml` with `plugin`, `enabled`, `consent`,
`was_on`, `address`, `room`, `member_name`, `team` and `[relay.groups]`
(`crates/starorg-core/src/config.rs:511-534`); the keyring entries for the token and the room
door, each naming its relay (research: `app/src-tauri/src/tokens.rs`); the signed-out marks
(research: `app/src-tauri/src/relay.rs:366-499`).

**At the first start of 2.2**

- 2.2 has its own table, **`[relay_plugin]`**, for everything the slot owns: its switch,
  `sharing`, `consent`, See my team, address, room, name and groups. Consent 3 is written only
  there: the sender is now code the user installs, so the 2.0 answer does not count.
- To `[relay]` 2.2 writes one thing: when `enabled` or `team` is on, both go off, `consent` goes
  to 0 and `was_on` is set. It looks at every start, so a trip back to 2.1 is settled too. It
  **never** writes `enabled = true` or a consent there. The reason: 2.0 and 2.1 share when
  `enabled` is true and `consent` is 2 **or higher** (`config.rs:537-542`), so a consent 3 in
  `[relay]` would start the old built-in sender after a downgrade without a question.
- The address, room, name and groups in `[relay]`, the keyring entries and the marks stay as they
  are. Going back to 2.0 or 2.1 still works, with sharing off.
- `Config::save` keeps `[relay]` and `[mcp]` from disk, so that an old copy in memory cannot
  switch sharing back on (`config.rs:65-95`). `[relay_plugin]` joins that list and changes only
  through its own function.
- Tests (S12): a config written by 2.2 after Start sharing gives `sharing() == false` when read by
  the 2.1 `RelayPrefs`; a stale `Config::save` leaves `[relay_plugin]` alone.
- Nothing is requested from GitHub by this step.

**What the user sees**

- Someone who never set up the relay: one new row in Plugins, "Telemetry relay: not installed",
  with Install. Nothing else.
- Someone who had it set up: once, a note: "The telemetry relay is now a plugin you install.
  Sharing is off. Your relay address and room are kept." with **Install** and **Not now**. The
  four team panels read "Needs the Telemetry relay plugin".
- Install shows what the plugin may do, that the app will ask GitHub at start and every 6 hours
  whether StarOrg has stopped the plugin, and that this cannot be switched off separately.
- After install: "Use your saved relay settings?" Yes copies address, room, name and groups into
  `[relay_plugin]` and moves the token and the door into the plugin's secret space,
  **unless that relay is marked signed out**; an unreadable marks file counts as every relay
  signed out. The old keyring entries and files are then deleted.
- Then the plugin switch, and **Start sharing** with its question again (consent 3). See my team
  is switched on again by the user.

**Someone who never installs the plugin** still has a bearer token and a room password in the
keyring and no Sign out button. So the row has a host action, "Remove saved relay sign-in",
which deletes both entries, the fallback files and the marks. It needs no plugin. It is offered
when `[relay]` holds an address; the keyring is not opened to find out.

**Join links** (`starorg-codex://relay/join?v=1`) keep opening the app. With the plugin missing
the dialog says the link needs the Telemetry relay plugin and offers Install; the pending link
is kept for its 10 minutes.

## 7. Off switch

The owner must be able to turn the relay off, also on PCs that already have it.

| Lever | Reaches | Speed |
|---|---|---|
| `blocked` entry in the index | Every 2.2 install that can reach GitHub | Within about 6 h while running, or at the next start (proposal) |
| The 7-day rule | Installs that cannot read the list | 7 days |
| Removing the release assets and yanking the versions | New installs | At once |
| An app release with the block compiled in | Installs that update | Per update |
| Turning off a relay server the owner runs | Its users | At once. **Not verified**: whether the owner runs one |

A stop cannot

- reach **2.0.x and 2.1**, where the relay is compiled in and no stop list exists. Only an app
  update helps, and "Check for updates" is off by default (`docs/updates.md`);
- reach an offline PC before the 7 days end;
- reach changed builds or forks (the code is MIT);
- switch off relay servers other people run;
- take back data already shared.

**The server cannot single out the plugin today.** The hello carries no client name or version
(`crates/starorg-relay/src/protocol.rs:205-231`), and the server lets a client without an
`Origin` header through (`sc-tel-relay` at `e34a185`, `src/lib.rs:973-978`). So that lever is all
or nothing: it also ends the relay's own web page. A `client` field in the hello would change
that; it is a change to the relay and its protocol, outside this branch.

**Who can undo a stop.** A block stays on a PC that has seen it until a signed statement lifts it
(sandbox spec, section 14). Someone who takes over the index repository can hide a new block from
PCs that have not seen it yet; then the app release with the block compiled in is the lever.

Owner question, recommended answer first: give 2.1 (and a 2.0.x update if 2.1 is far) a small
check of the same `blocked` list for the built-in relay, so that a stop reaches those versions
at least where updates are installed. It is one fetch on the patch-repo transport and one state;
it is outside this branch.

## 8. What is lost for users

- After the update the relay is not there until it is installed, and sharing is off for everyone.
- Install needs GitHub. A PC that cannot reach it cannot install in 2.2.
- With the plugin installed the app asks GitHub at start and every 6 hours, whether or not
  "Check for updates" is on. GitHub sees the IP address and the app's name and version.
- A relay on a network without internet stops connecting after 7 days without a stop-list read.
- A relay at a private or loopback address needs one extra confirm.
- The five-step setup wizard is gone; one page opens at the first missing item.
- Turning a group off, or changing the room or the name, reconnects, and with See my team on the
  team is empty for a moment. In 2.0 a group turned off did stop the publisher as well.
- A relay whose name changes from a public to a private address asks again before it connects.
- Going back to 2.0 or 2.1 after "Use your saved relay settings" means signing in again there.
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
| R1 | M | sandbox S3 | Workspace, `relay-guest` with the four exports, `relay-mock-host`, the fixtures copy and its drift test | Local tests here; a do-nothing plugin loads in the app's ignored engine test, by hand, through `STARORG_PLUGIN_WASM` |
| R2 | L | R1; copies text rules from sandbox S1 | `relay-core`: protocol, the state machine as one function, sign-in, renewal | The publisher's timing and stop cases, ported to the mock host one by one |
| R3 | M | R2 | The room picture and the `team` action with its counters | The team tests; a stuffed snapshot gives a team inside the host's caps |
| R4 | S | R1 | `xtask pack`, the limits, notices generation | The app's reader (S4) accepts the package, by hand, through `STARORG_RELAY_PLUGIN` |
| R5 | S | owner | Hardware-key two-factor sign-in on the account; repositories, rules, deploy key, the `release` environment, the key pair and the offline spare | A release from a test tag on a throwaway repository |
| R6 | S | R4, R5 | `mirror.yml`, `release.yml` with the statement job, the index entry, the first signed statement | The first signed release installs in a 2.2 build (S15) |

## 10. Open (recommended answer first)

**Owner's answers (2026-12-25):** 1, accepted. 2, build and sign on the public side with the
owner's approval. 3, **no**: 2.1 gets no stop list, so 2.0.x and 2.1 can be stopped only by an app
update. The rest stands as recommended until the owner says otherwise.

1. **What stays in the app** (section 1): accept that the network client, the filter, the consent,
   the join link and four relay-shaped paths stay compiled in. The sandbox gives no other way; the
   companion program that would was not chosen.
2. **What the mirror copies** (section 4): a source snapshot for each release, then a build and a
   signature on the public side with one approval click. Recommended because the signing key and
   any token that can write releases then never exist on the private side. Otherwise: build and
   sign privately and copy the finished release across with a cross-repository token, with no
   click.
3. **A stop for 2.0.x and 2.1** (section 7): yes, in 2.1.
4. **Repository names** (section 2): as proposed.
5. **Plugin version**: `2.0.0`.
6. **Old keyring entries after the import**: delete them. Otherwise two copies of a bearer token
   stay on the PC.
