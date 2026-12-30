---
title: "2.x plugin repo structure: built-ins, third-party repos and the plugin index"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# 2.x plugin repo structure: built-ins, third-party repos and the plugin index

Part of [the 2.x framework](v2-plugin-framework.md). Says where plugin code and manifests live:
in this repository (built-ins), in a third-party author's repository (tier 2 and tier 3), in a
plugin repository the app reads (the index), and on the user's disk once installed. Draft;
nothing here is built.

**2026-12-25, what 2.3 takes from this spec** ([plugin sandbox](plugin-sandbox.md), section 19).

- Open 10 is answered: a core-module engine (wasmi). `wit/` becomes a folder of golden event and
  action fixtures; there is no import header, because a plugin imports nothing.
- Open 1: packages listed by the official index are signed with minisign under a StarOrg plugin
  key. Author keys stay open.
- Open 4: the official index opens in 2.3 with one first-party entry. The app reads one generated
  `index.json`; `entry.toml` stays the source it is generated from. The index gives no text or
  link to show; a small signed statement beside it carries the minimum version and lifted blocks.
- Section 4: the package gains `THIRD_PARTY_NOTICES.md`.
- Section 5, rule 1: "no redirect to another host is followed" cannot work for a GitHub release
  asset (research: it answers 302 to another GitHub host). One redirect to that host is allowed
  for the package download only.
- Section 5, rule 6: the stop-list check runs while a network plugin is installed and has no
  switch of its own. The `[plugin_repos] download` switch waits with "add a repository".
- Section 2: `tools.starorg.relay` is carried by a signed package through a compiled-in slot.
- PR8 to PR13: reduced or waiting, per the table in the sandbox spec. The SDK repository waits.

## Scope and non-goals

In scope

- The folder layout for built-in plugins in this workspace, and the edits each new crate needs.
- The layout of a third-party plugin repository, for a loopback API client (tier 2) and for a
  WebAssembly plugin (tier 3), and a template repository for each.
- What this project publishes for authors (the SDK), and how its version relates to api `"1"`.
- The layout of a plugin repository (the index the app reads), on the patch-repo model
  ([patch repos](patch-repos.md)), and the official one.
- The on-disk layout of installed plugins in the app's data folder.
- Id, name, version and compatibility rules.
- A note on a shared UI kit for plugin panels and overlays (P6).

Not in scope (owned elsewhere)

- The manifest keys and their parse rules: [v2-plugin-host.md](v2-plugin-host.md) section 2.
  This spec adds no key to `plugin.toml` in api `"1"`.
- What a tier may do, hash pinning, update review, signing: [v2-threat-model.md](v2-threat-model.md)
  (T1, T2, T3; rules R5 to R11; Open 1, 6, 7).
- The `/v2` routes, tokens and scopes: designed in P4, no spec yet.
- The WebAssembly engine and the host interface itself: research task R2 (umbrella section 4).

Non-goals

- No loader, no index and no SDK ships in 2.0. Everything under "third party" is P4 or P5.
- No native third-party code, ever (umbrella section 4, option C rejected).
- A plugin never writes to the game install and never rides the app updater (threat model R9).

## Design

### 1. In this repository: built-in plugins

All plugin crates live under `crates/`. A top-level `plugins/` folder is not used: the walker
in `crates/starorg-cli/tests/no_http.rs` reads only `crates/<name>/Cargo.toml`, so a crate
outside `crates/` would escape the "CLI never links it" check (umbrella section 8).

```text
crates/
  starorg-signals/              P1  catalogue and bus
  starorg-plugin-api/           P2  manifest types and parser, capability types, Plugin trait,
                                    API_MAJOR. The only crate a plugin crate needs.
  starorg-plugin-host/          P2  registry, lifecycle, broker, audit, binding engine. App only.
  starorg-devices/              P3  device registry, HID transport. App only.
  starorg-plugin-virpil/        P3  first plugin with its own crate
    Cargo.toml
    plugin.toml                     the manifest, embedded with include_str!
    src/lib.rs                      pub fn plugin() -> impl Plugin
    tests/
  starorg-plugin-<name>/        later built-ins, same shape
app/src-tauri/src/plugins/      P2  built-ins that cannot leave the app crate yet
  mod.rs                            builtins(): the one list of compiled-in plugins
  telemetry/plugin.toml             tools.starorg.telemetry
  telemetry/mod.rs
  bridge/plugin.toml                tools.starorg.bridge
  bridge/mod.rs
  mcp/plugin.toml                   tools.starorg.mcp
  mcp/mod.rs
```

Rules

1. **One manifest file per plugin, beside its code, named `plugin.toml`.** The same file name
   and the same parser as a third-party plugin. No manifest is written as a Rust literal.
2. **Crate name is `starorg-plugin-<name>`**, folder `crates/starorg-plugin-<name>`. The crate
   depends on `starorg-plugin-api` (and `starorg-devices` for a device driver). It never
   depends on `starorg-plugin-host`, on the app crate or on another plugin crate.
3. **One registration list.** `app/src-tauri/src/plugins/mod.rs` has `builtins()`, which
   returns every compiled-in plugin. The app calls `Registry::register_builtin` for each and
   then `seal()`. A feature-gated plugin contributes its manifest and a stand-in in every
   build (v2-plugin-host.md section 12), so the list has the same ids in every flavour.
4. **A built-in moves from `app/src-tauri/src/plugins/<name>/` to its own crate** when it no
   longer needs the Tauri runtime. The id, the manifest and the folder name `<name>` stay.
5. **Per new crate, in the same PR:** the six edits in v2-plugin-host.md section 11
   (workspace member and dependency, lints, `cli-deps` pattern, `no_http.rs`,
   `release-please-config.json`, AGENTS.md layout row). All crates keep `publish = false`
   and the single workspace version; see section 4 for what authors get instead.

Tests that hold the layout

- The graph test (v2-plugin-host.md, H-tasks) runs `seal()` over `builtins()`.
- A new test walks `crates/starorg-plugin-*/` and `app/src-tauri/src/plugins/*/` and fails
  when a folder has no `plugin.toml`, when a `plugin.toml` on disk is not in `builtins()`, or
  when a built-in's id does not start with `tools.starorg.`.
- The existing lints walk (`[lints] workspace = true` in every `crates/*/Cargo.toml`).

### 2. Ids, names and versions

| Field | Rule |
|---|---|
| `id` | Reverse-DNS, 3 or more labels, `a-z 0-9 -`, at most 64 chars (v2-plugin-host.md). The first labels are a domain or account the author controls: `io.github.<user>.<name>` for a GitHub account |
| Reserved | `tools.starorg.*` is for plugins in this repository. A manifest that is not compiled in and claims it is refused (threat model R10). `starorg.*` is not a valid id (two labels) and is also refused as a first label, so nobody can look first-party. The built-ins were `com.voidput.*` until 2.0.0-alpha; the namespace follows the app's own reverse-domain id (`tools.starorg.codex`, for starorg.tools). A host moves plugin storage saved under an old id (`com.voidput.x.kv`) to the new one at start (`LEGACY_BUILT_IN_PREFIX`, `storage::migrate_legacy_ids`); a file already under the new name wins |
| Folder and file names | The last label of the id, kebab-case: `com.example.lights` lives in `plugins/com.example.lights/` in an index and in a repo named freely by its author |
| `version` | `MAJOR.MINOR.PATCH`, three numbers, no pre-release tag in api `"1"`. An index never lists two files for one id and version |
| `api` | The plugin API major, a string. The host refuses any value but its own `API_MAJOR` |
| `min_app` | Optional. Lowest app version the author tested |

An id is never reused for another plugin, and a plugin that changes hands keeps its id only if
the old owner publishes the hand-over in the old repository (Open 5).

### 3. A third-party repository, tier 2: a loopback API client (P4)

A tier 2 plugin is a separate program. The app does not install, start or update it. Its
repository is the author's business; the app needs exactly one file from it.

```text
my-overlay/                      any language, any build
  plugin.toml                    the manifest the user imports into the app
  README.md
  LICENSE
  src/ ...
```

- The manifest has `kind = ["sink"]` (or `server` is refused for tier 2), `[capabilities]`
  with `signals` and nothing that needs the host to act for it (`hid`, `storage` and `net`
  are refused: the program does its own I/O, outside the app's control). The scopes of the
  token are the manifest's `signals` list.
- The user adds it in Settings, Plugins, "Add an app": pick the `plugin.toml` or paste its
  URL. The app shows the name, the id and the signals asked for, and issues a token for that
  id. The token is shown once and stored hashed.
- The program reads `/v2` on loopback with the token. Nothing is copied into the app's data
  folder except the manifest and the token record.
- An index (section 5) may list a tier 2 plugin with `tier = "client"`; the entry then has a
  manifest and a home page and no artefact. The app still installs nothing.

### 4. A third-party repository, tier 3: a WebAssembly plugin (P5)

Assumed: the engine picked in research R2 takes components with a WIT interface. If R2 picks
a core-module engine, `wit/` becomes a header of imports and the rest of this section stands.

```text
starorg-lights/
  plugin.toml                    the manifest (same keys as a built-in, minus built-in-only)
  Cargo.toml                     or any toolchain that builds wasm
  src/lib.rs
  wit/
    deps/starorg-plugin/         copied from the SDK release, never edited
      world.wit                  host interface for api "1"
  assets/
    icon.svg                     optional, at most 32 KiB, shown in the Plugins list
  tests/
    replay.rs                    runs the plugin in the SDK's mock host
    fixtures/*.signals.jsonl     signal recordings from the mock generator only
  LICENSE                        required; SPDX id repeated in the index entry
  README.md
  CHANGELOG.md
  .github/workflows/
    ci.yml                       build, test, `starorg-plugin check`
    release.yml                  on a tag: build, pack, attach the package to a release
```

**The package.** A release is one file, `<id>-<version>.scplugin`: a zip with a fixed layout
and nothing else.

```text
plugin.toml
plugin.wasm
assets/icon.svg                  optional
LICENSE
```

Limits are checked by the packer and again by the app: at most 8 MiB packed, at most 16 files,
no path with `..` or a leading `/`, no symlink. The package's SHA-256 is what an index pins and
what a grant is stored against (threat model R6, R11).

**What this project publishes for authors.** A second repository,
`voidput/starorg-codex-plugin-sdk`, MIT:

```text
starorg-codex-plugin-sdk/
  wit/starorg-plugin/world.wit   the host interface, one folder per API major
  crates/
    starorg-plugin-sdk/          guest-side Rust bindings and helpers
    starorg-plugin-test/         mock host: replays *.signals.jsonl, records outputs
    starorg-plugin-cli/          `starorg-plugin`: new, check, pack, replay
  templates/
    wasm-rust/                   the tree above, ready to rename
    client-node/                 tier 2 starter
  catalogue/catalogue.v1.json    the signal catalogue, exported from starorg-signals
  docs/
```

- It is a separate repository so the app workspace keeps `publish = false` and one version,
  and so an SDK fix does not wait for an app release.
- **Versioning.** The SDK is `1.x.y` for api `"1"`. Its major always equals `API_MAJOR`.
  A minor adds host functions or catalogue signals; a plugin built against SDK 1.3 that uses a
  1.3 function sets `min_app` to the first app that has it. A removal or a changed function
  is api `"2"`, a new `wit/` folder and SDK `2.0.0`.
- **Source of truth.** The WIT file and the catalogue export are generated in this repository
  (from `starorg-plugin-api` and `starorg-signals`) and copied to the SDK repository by a
  release job. A test in this repository fails when the committed export differs from the
  code, the same pattern as `samples_match_the_committed_file`.
- **Where it is published.** Recommendation: git tags only at first (`starorg-plugin-sdk =
  { git = ..., tag = "v1.0.0" }`), crates.io once api `"1"` has been stable for one release
  (Open 2).
- `starorg-plugin check` runs the app's own manifest parser (the SDK depends on a published
  copy of the parser, or vendors it: Open 3) and the package limits, so an author sees the
  same error the app would show.
- Test fixtures come from the mock generator. A recording of a real session is never a
  fixture and never goes into a template: the no real player data rule of this repository is
  repeated in the template's README and in the index's review checklist.

### 5. A plugin repository: the index the app reads (P5)

Same model as a patch repository: a public GitHub repository with a fixed layout, added by
the user, fetched without a token, pinned by commit and by content hash. The official one is
`voidput/starorg-codex-plugins`. A user can add others; an added repository gets the same
one-time review as an added patch repository.

```text
starorg-codex-plugins/
  plugin-repo.toml               name, description, format = 1, maintainer contact
  plugins/
    com.example.lights/
      entry.toml                 the index entry
      plugin.toml                copy of the manifest of the newest listed version
      icon.svg                   optional
  README.md
  CONTRIBUTING.md                the review checklist
  .github/workflows/check.yml    runs `starorg-plugin check-repo .`
```

```toml
# plugins/com.example.lights/entry.toml
id = "com.example.lights"
tier = "wasm"                    # "wasm" | "client"
source = "https://github.com/example/starorg-lights"
license = "MIT"                  # SPDX id

[[version]]
version = "0.2.0"
api = "1"
min_app = "2.2.0"
url = "https://github.com/example/starorg-lights/releases/download/v0.2.0/com.example.lights-0.2.0.scplugin"
sha256 = "<64 hex>"
size = 183204
# signature = "<minisign>"       # reserved; see Open 1

[[version]]
version = "0.1.0"
api = "1"
url = "..."
sha256 = "<64 hex>"
size = 170112
```

Rules

1. **The index holds no code.** Entries, manifests and icons only. The package is downloaded
   from `url`, which must be an `https` GitHub release asset of the `source` repository. No
   redirect to another host is followed.
2. **Hash and size decide.** A download whose size or SHA-256 differs from the entry is
   deleted and reported. The app never loads a package that is not listed, except one the
   user loads by hand from a file (developer path, section 6).
3. **`plugins/<id>/plugin.toml` must equal the manifest inside the package** of the newest
   version. `check-repo` verifies it; the app verifies it again after download and trusts the
   one in the package.
4. **Versions are append-only.** An entry's `[[version]]` for a published version never
   changes its `sha256`. To pull a version, add `yanked = "reason"`; the app then offers no
   install and tells users who have it.
5. **Review flow** in the official repository: a pull request adds or extends one entry;
   `check.yml` runs the parser, downloads the package, checks hash, size, limits, manifest
   equality, id ownership (the `source` host and account match the id's first labels, or a
   file in the source repository states the id) and that `tools.starorg.*` is not used. A
   maintainer then reads the capability list. Review covers the manifest and the listing,
   not a code audit; the README says so.
6. **The app's requests** follow the patch-repo ones: the repository record and newest
   commit from `api.github.com`, folder listings and files from `raw.githubusercontent.com`,
   at app start and on "Check now", at most every 6 hours, never from the CLI or the MCP
   server. A new switch, off by default, in Settings, Online and privacy. Privacy note text is
   owed with P5.

### 6. On the user's disk

Everything is under the app's data folder, beside `patch-repos/`. Nothing is written to the
game install.

```text
<data>/
  plugin-repos/
    <repo-id>/                   cache of one index: plugin-repo.toml, plugins/*/entry.toml
  plugins/
    installed.toml               id, version, sha256, origin repo, approved capabilities
    packages/
      <id>/<version>/            unpacked, read-only after unpack
        plugin.toml
        plugin.wasm
        assets/
    data/
      <id>/                      the plugin's own storage (`storage` capability), capped,
                                 removed on uninstall (threat model R5)
                                 (amended 2026-12-29: kept or deleted as the user answers at
                                 uninstall; plugin sandbox 22.9.5. A sandboxed plugin's
                                 database is plugins/data/<id>/data.db, 22.9.2)
    clients/
      <id>.toml                  tier 2: manifest copy and hashed token record
    dev/
      <id>/                      a package loaded by hand; marked "unreviewed" in the list
```

- `installed.toml` is the app's file. A plugin cannot read or write it. An update writes a new
  `<version>` folder, waits for the user's approval of the capability diff (threat model R7),
  then switches the pointer and removes the old folder.
- A package is opened only from `packages/` or `dev/`, and only when its SHA-256 matches
  `installed.toml`.
- Removing a plugin removes `packages/<id>`, `data/<id>` and its grants. Bindings that name
  its devices stay in the profile and read "plugin not installed".
- The Store package redirects `<data>` (`docs/windows.md`); the layout below it is the same.
  Tier 3 is `unavailable` in the Store build until the policy check (threat model Open 7).
- Config: no new key in 2.0. P5 adds `[plugin_repos] download` (default `false`) on the
  `[patch_repos] download` pattern.

### 7. Plugin UI kit (P6, note only)

Panels and overlays are a P6 kind. When they arrive, plugin UI should style against one
shared token set, so a panel from a stranger looks like part of the app and stays readable
over the game.

The set is our own: colours, spacing, type sizes and lamp states as CSS custom properties, the
component classes that use them, one attribute that switches to a shipmaker's look (the looks of the
panel designer), compatibility down to Chromium 103 (an OBS browser source), and fonts under the SIL
Open Font License. Possible uses:

- the token set for plugin panels and for the OBS overlay plugin (P4);
- shipmaker accent colours as LED colour presets in the binding editor (P3).

It lives in the SDK repository as `ui/` (tokens and component CSS, versioned with
the SDK) and the app vendors the same release, so plugin authors and the app use one copy.

## Phases

| Phase | From this spec |
|---|---|
| P2 | `app/src-tauri/src/plugins/` with three `plugin.toml` files, `builtins()`, the layout test |
| P3 | `crates/starorg-plugin-virpil/` in the section 1 shape |
| P4 | Tier 2: "Add an app", `<data>/plugins/clients/`, the `client-node` template, first SDK repository with the catalogue export |
| P5 | Tier 3: package format, SDK crates and CLI, WIT export, plugin repositories, `<data>/plugins/` and `plugin-repos/`, the official index |
| P6 | UI kit |

## Tasks

| Id | Size | Phase | Depends on | What | How it is checked |
|---|---|---|---|---|---|
| PR1 | S | P2 | host H1 | `app/src-tauri/src/plugins/mod.rs` with `builtins()`; one `plugin.toml` per built-in | Graph test runs over `builtins()` |
| PR2 | S | P2 | PR1 | Layout test: every plugin folder has a manifest, every manifest is registered, built-in ids start with `tools.starorg.` | Unit test; fails when a folder is added without registration (tried once) |
| PR3 | S | P2 | host H1 | Reserved-prefix and first-label rules in the manifest parser (`tools.starorg.*`, `starorg`) for non-built-in origins | Parser tests |
| PR4 | S | P3 | PR2 | `crates/starorg-plugin-virpil` in the section 1 shape, with the six per-crate edits | Gates; `cli-deps` |
| PR5 | M | P4 | `/v2` design | Tier 2 import: manifest check (refused keys), token record, `clients/` folder | Tests: refused `hid`, `storage`, `net`; token stored hashed |
| PR6 | S | P4 | PR5 | Catalogue export `catalogue.v1.json` and its "matches the code" test | Unit test |
| PR7 | S | P4 | PR6 | SDK repository created with `catalogue/`, `docs/`, `templates/client-node` | Template runs against the mock bridge |
| PR8 | M | P5 | R2 | WIT (or import header) generated from `starorg-plugin-api`; committed export and test | Unit test |
| PR9 | M | P5 | PR8 | Package format: packer and reader with the limits; zip-slip and symlink cases | Tests with hostile archives |
| PR10 | L | P5 | PR8, PR9 | SDK crates: guest bindings, mock host, `starorg-plugin` CLI; `wasm-rust` template | Template builds, packs and passes `check` in its own CI |
| PR11 | M | P5 | PR9 | `plugin-repo.toml` and `entry.toml` parsers; `check-repo` | Tests: changed hash for a published version, manifest mismatch, reserved id |
| PR12 | L | P5 | PR11, threat model R6 to R9 | App side: fetch, cache, install, update review, remove; `<data>/plugins/` layout; the Online and privacy switch | Update-flow tests from the threat model (T2); nothing written outside `<data>` |
| PR13 | S | P5 | PR11 | Official repository `voidput/starorg-codex-plugins` with `check.yml` and CONTRIBUTING | Its CI passes on an example entry |
| PR14 | S | P6 | Open 6, 7 | UI kit decision; vendor or drop | Decision note |

## Tests and gates

- All gates in AGENTS.md apply to this repository's part. P2 and P3 add no third-party crate.
  P5 adds a zip reader and the engine from R2: `cargo deny`, `scripts/gen-notices.sh` and the
  size of the installer are checked then.
- The CLI and `starorg-mcp` never link any plugin crate: the `cli-deps` pattern and
  `no_http.rs` gain each name.
- No test downloads from the network. Index and package tests use folders and files built in
  the test.
- Fixtures: mock signals only. No real handle, GEID, character name or account id in any
  template, fixture or example entry.
- Install tests assert that every path written is under the test's data folder.

## Docs to update when built

- `AGENTS.md`: layout rows for each new crate and for `app/src-tauri/src/plugins/`; the rule
  "plugin crates live under `crates/`, named `starorg-plugin-<name>`, with a `plugin.toml`".
- [CI](../../ci.md): each new crate name in the `cli-deps` rule; the layout test.
- [Privacy](../../privacy.md) and [user guide](../../user-guide.md): plugin repositories, the
  new switch, what is requested and when (P5); "Add an app" and tokens (P4).
- [Release](../../release.md): the SDK export job and the second repository.
- A new truth note, `docs/plugin-authoring.md`, replaces the author-facing parts of this spec
  once P5 ships; the SDK repository links to it.
- `docs/Home.md`, `docs/README.md`: index lines.

## Open

Each is designed under the stated assumption. None is decided here.

1. **Signing of packages** (threat model Open 1, umbrella open 6). Assumed: SHA-256 pinning
   in the entry is the floor; `signature` is a reserved key. Recommendation: follow the threat
   model: minisign required for anything an index lists, author key pinned at first install.
2. **Where the SDK is published.** Assumed: git tags. Recommendation: git tags until api `"1"`
   has shipped in one stable app release, then crates.io under the same names.
3. **How the SDK gets the manifest parser.** `starorg-plugin-api` is `publish = false` and
   versioned with the app. Options: vendor a copy into the SDK by the export job; or publish
   the API crate on its own version. Recommendation: vendor by the export job; one source,
   no second release train in this workspace.
4. **An official index before signing is settled.** The threat model (Open 6) recommends no
   curated list until signing is decided. This spec designs `voidput/starorg-codex-plugins`
   anyway, because the patch-repo precedent has an official repository. Recommendation: build
   the index format and the "add a repository" path in P5; open the official repository only
   together with the signing decision.
5. **Proof that an author owns an id.** Assumed: the `source` account matches the id's first
   labels, or the source repository carries a file naming the id. Recommendation: that check
   in `check-repo`, and a hand-over needs a commit in the old repository.
6. **Styles of other makers.** Recommendation: nothing from another project is vendored without a
   licence that allows it and a line in the third-party notices.
7. **Shipmaker colours.** Settled: our own picks (panel designer, "Looks"), no values from the game.
8. **Package extension and format.** Assumed: `.scplugin`, a zip. Recommendation: keep zip
   (one small reader, no new format); pick the extension with the UI name (umbrella open).
9. **Tier 2 manifests in an index.** Assumed: allowed, with `tier = "client"` and no artefact.
   Recommendation: allow; it gives OpenDeck-style tools one place to be found without the app
   running their code.
10. **Engine shape** (research R2). Assumed: components with WIT. If a core-module engine is
    chosen, PR8 exports an import header instead; nothing else in this spec changes.
11. **A plugin repository on a host other than GitHub.** Assumed: GitHub only, as for patch
    repositories. Recommendation: keep; one host to reason about in the privacy note.
