# AGENTS.md

Working notes for AI coding agents and people new to the repo. [CONTRIBUTING.md](CONTRIBUTING.md)
holds the commit rules and checks; this file adds the map and the rules that are easy to miss.
For patches (text fixes and code changes) see [PATCH.md](PATCH.md).

## Layout

Rust workspace (`Cargo.toml`, edition 2024, toolchain pinned in `rust-toolchain.toml`) plus a
Tauri 2 + Svelte 5 app. `unsafe_code` is forbidden workspace-wide.

| Path | Owns |
|---|---|
| `crates/starorg-core` | Everything that does not read `Data.p4k`: discovery, `global.ini` parsing (`ini.rs`), enhancements (`enhance/`), patch engine (`patch.rs`, built-in patches in `patches/`), merge and validation (`merge.rs`, `validate.rs`), apply, backups, profile and state (`state.rs`), app folders (`appdirs.rs`), `OUTPUT_VERSION` (`src/lib.rs`) |
| `crates/starorg-data` | Reads `Data.p4k` via StarBreaker; the only crate that depends on StarBreaker (pinned git rev in the root `Cargo.toml`) |
| `crates/starorg-gamedata` | Rust port of sc-gamedata: game data domains as JSON (see its `README.md`) |
| `crates/starorg-mcp` | Experimental local MCP server, read-only ([docs/mcp.md](docs/mcp.md)). Its one writer is `src/designs/drafts.rs`: an assistant's cockpit drafts, behind a switch that is off by default ([spec](docs/plans/specs/mcp-cockpit-designs.md)) |
| `crates/starorg-net` | HTTPS transport for the opt-in network features |
| `crates/starorg-telemetry` | Experimental live telemetry: the game's local gRPC service on loopback, schema read at run time from the user's `StarCitizen.exe` (nothing CIG-derived in the repo; tests use `mock`) |
| `crates/starorg-bridge` | Telemetry bridge transport for the app only: loopback HTTP + server-sent events on `std::net`, Host/Origin guard, caps, ETag. Off by default, opt-in. The CLI and MCP crates must never depend on it (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-lan` | LAN view transport for the app only: HTTP + server-sent events on `std::net` for devices paired on a private network; private-IPv4 bind only (never `0.0.0.0`), peer filter, exact-IP Host/Origin guard, security headers, HMAC-SHA-256 primitives. In every shipped app build (app feature `lan`, in its `default`), off until the user turns it on. The CLI and MCP crates must never depend on it (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-share` | The telemetry relay's pure rules ([plugin sandbox spec](docs/plans/specs/plugin-sandbox.md), S1): join link and its scheme (`link.rs`), relay address (`addr.rs`), data groups and the allowlist filter (`groups.rs`, `filter.rs`), room ids and the "my rooms" shapes and limits (`rooms.rs`), secrets that never print (`secret.rs`), the team the window reads with its text rules, aging and alert counters (`team.rs`, S6), the label rules and `clean_reason`. No socket, no HTTP, no async runtime, no clock. `starorg-relay` depends on it and re-exports it under its old paths. Only the app, `starorg-relay`, `starorg-plugin-host` and `starorg-plugin-net` may depend on it for now; the CLI and MCP crates must never (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-plugin-net` | Host network services for sandboxed plugins ([plugin sandbox spec](docs/plans/specs/plugin-sandbox.md) section 9, S7): the address check on every WebSocket connect, POST and GET (`target.rs`: every answer sorted into public, private or link-local, loopback; IPv4-mapped and translated by the IPv4 inside; unspecified, multicast, reserved and the app's own ports refused; a resolver trait for tests), one WebSocket on `/ws` with section 7's caps, the reconnect floor, the final-close lock keyed by address and room and the host's typed read of `room_id` (`ws.rs`), the two POSTs as a closed enum (`http.rs`), the room check `GET /rooms` and `/healthz` (`rooms.rs`), the loopback sign-in callback (`signin.rs`), requests to the hosts a plugin's manifest names (`named.rs`, section 22.4.2: HTTPS on 443, public answers only, a host many accounts share only with a path prefix). Copied from `starorg-relay`, which stays until S16; the app calls `named.rs` with the `sandbox` feature and nothing else yet. No new third-party crate. Only the app may depend on it; the CLI and MCP crates must never (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-plugin-wasm` | The WebAssembly engine for sandboxed plugins ([plugin sandbox spec](docs/plans/specs/plugin-sandbox.md) sections 3, 4 and 7, S2): `Module::load` and `load_capped` (a lower memory cap for one plugin; at most 4 MiB, no import, the four exports, only the proposals a stable Rust build uses), `Sandbox` (one instance: one event in, its actions out; deadlines by fuel slices, the stop flag, a trap, three overruns in a minute or 2 s of work in 10 s fail the plugin). wasmi, pinned exactly, is named in `engine.rs` only. Knows no particular plugin; no I/O, no threads. Test guests are WebAssembly text in `tests/hostile.rs`. The app links it with the cargo feature `sandbox` only (`src/plugins/sandbox/`, no shipped build). Only the app may depend on it; the CLI and MCP crates must never (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-signals` | Signal catalogue and in-process bus for the 2.x plugin framework ([spec](docs/plans/specs/v2-signals.md)): a fixed, append-only list of named values with a latest sample each, change streams, rate caps, and two built-in-only frame classes. No I/O and no type that can cause a game action. The app fills it from every telemetry stream and the Game.log missions fold (`app/src-tauri/src/signal_feed.rs`); the plugin host brokers it. Only the app and `starorg-telemetry` may depend on it; the CLI and MCP crates must never (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-plugin-api` | Plugin API for the 2.x plugin framework ([spec](docs/plans/specs/v2-plugin-host.md)): the manifest types and strict parser, the `Plugin` trait, `PluginCtx`, state, reason and availability types, `API_MAJOR`; module `wasm`: the sandboxed plugin's event and action types, closed lists and golden fixtures (`fixtures/wasm-v1/`, [spec](docs/plans/specs/plugin-sandbox.md) section 4). No I/O, no threads. Only the app, the plugin host and `starorg-plugin-wasm` may depend on it; the CLI and MCP crates must never depend on it (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-plugin-host` | Plugin host for the 2.x plugin framework ([spec](docs/plans/specs/v2-plugin-host.md)): registry and graph check (`seal`), one reconciler thread for every state change, `catch_unwind` around every plugin call, holds and `demand`, the capability broker with implicit grants for built-ins, the audit ring (ids and counts, never values), the action service (`Press` built by the host only), capped per-plugin storage, a sandboxed plugin's `team` action rebuilt into `starorg_share::team::Team` (`team_input.rs`, S6), the generic runner of sandboxed plugins (`src/sandbox/`, S9a: grants, gate, queue, services, the run time of all plugins; no engine and no I/O), installing sandboxed plugins (`bundle.rs`, `package.rs`, `review.rs`, `installer.rs`, `installed.rs`, `saved.rs`, S10: file or official list, review, one-time ticket, `installed.toml`, saved data; dialogs, requests and stopping a plugin are the app's, behind `Side`), and the binding engine with the `[devices]` table of profile schema 4 (`src/bindings/`, [devices spec](docs/plans/specs/v2-devices-and-bindings.md)). No Tauri, no async runtime, no game knowledge. The app registers its built-ins (Live telemetry, the bridge, the MCP server) in `app/src-tauri/src/plugins/`. Only the app may depend on it; the CLI and MCP crates must never depend on it (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-devices` | Device lights for the 2.x plugin framework ([spec](docs/plans/specs/v2-devices-and-bindings.md)): device identity, output and input kinds, the `DeviceDriver` and `DeviceIo` traits, the registry with one worker thread per open device (frame merge and diff), the write guard (never-send list, grant, size, rate) and the mock transport and devices. Names no signal (`kind = device` plugins get none). The HID transport over `hidapi` is behind the cargo feature `hid`, off by default ([decision](docs/decisions/hid-library.md)). Only the app and the plugin host may depend on it; the CLI and MCP crates must never depend on it or on `hidapi` (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-plugin-virpil` | Virpil LEDs, the first device plugin of the 2.x framework ([spec](docs/plans/specs/v2-virpil-leds.md)): `tools.starorg.virpil`, experimental and off by default. The codec (`proto.rs`, the only place that builds a report: identity read, LED frame, reset on report `0x02`), the device table (`data/devices.toml`, our own data), the session (frames, the reset rules, the length probe, the "written to" marker in plugin storage). Byte values no spec gives are not in the repo: `Layout::MEASURED` is `None` and the driver sends nothing until the owner moves them in. Tests use a fake port and a synthetic layout. Only the app may depend on it (app feature `virpil`); the CLI and MCP crates must never (`no_http.rs`, CI `cli-deps`) |
| `crates/starorg-cli` | The `starorg-codex` binary. Must not pull in GTK or an HTTP client (CI `cli-deps` job) |
| `app/src-tauri` | Crate `starorg-codex-app`: the Tauri shell. Command contract in `src/contract/` (`types.rs`, `mod.rs`, real backend in `real/`, `mock.rs`; the Plugins half in `plugins.rs`, `real/plugins.rs`, `mock_plugins.rs`; the Devices half in `devices.rs`, `real/devices.rs`, `mock_devices.rs`; Joystick slots in `joysticks.rs`, `real/joysticks.rs`, `mock_joysticks.rs`, its pure part in `src/joysticks/`; Settings backup in `settings_backup.rs`, `real/settings_backup.rs`, `mock_settings_backup.rs`, its pure part, the only code that writes the game's `user/`, in `src/settings_backup/`). Built-in plugins in `src/plugins/` (one `plugin.toml` each; Virpil LEDs is the crate's, or a stand-in without the `virpil` feature). Device lights runtime in `src/devices/` (registry, the binding engine's own thread, layout files) |
| `app/src` | Svelte 5 UI. `lib/contract/samples.gen.json` is generated from the Rust mock and type-checked against the TS types |
| `app/tests` | Node unit tests (`*.test.ts`); golden files in `app/tests/fixtures/` |
| `fixtures/` | Shared test vectors (coverage, ship names) |
| `crates/*/tests/fixtures/` | Per-crate fixtures. Synthetic only |
| `docs/` | Obsidian-compatible vault: user guide, specs, decisions, CI and release notes |
| `scripts/` | `gen-notices.sh`, `obsidian_frontmatter.py`, `install-linux.sh`, comparison helpers |

More on the app: [app/README.md](app/README.md).

## Gates (what CI runs)

Run from the repo root. CI (`.github/workflows/ci.yml`) runs the `rust` job on `ubuntu-latest`
and `windows-latest`.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --release --locked -p starorg-cli --test worker    # release profile, panic=unwind
(cd app/src-tauri && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked)
(cd app/src-tauri && cargo clippy --all-targets --locked --features store -- -D warnings \
  && cargo test --locked --features store --lib -- update plugins)   # Microsoft Store flavour
(cd app/src-tauri && cargo clippy --all-targets --locked --features relay -- -D warnings \
  && cargo test --locked --features relay --lib)   # the telemetry relay (not in the default build since 2.3)
(cd app/src-tauri && cargo clippy --all-targets --locked --features virpil -- -D warnings \
  && cargo test --locked --features virpil --lib)   # Virpil lights (HID on); then the device crates:
cargo test --locked -p starorg-devices -p starorg-plugin-virpil --features starorg-devices/hid,starorg-plugin-virpil/hid
(cd app/src-tauri && cargo clippy --all-targets --locked --features sandbox -- -D warnings \
  && cargo clippy --locked --features sandbox,store -- -D warnings \
  && cargo test --locked --features sandbox --lib -- plugins)   # plugins from packages
(cd app/src-tauri && cargo clippy --all-targets --locked --no-default-features --features lan,overlay,relay-plugin -- -D warnings \
  && cargo test --locked --no-default-features --features lan,overlay,relay-plugin)   # the relay as a plugin
cargo deny --workspace --all-features check
scripts/gen-notices.sh --check   # warning only in CI; needs cargo-about and npm ci in app/

cd app && npm ci && npm run check && npm test && npm run build
```

`npm run build` is not in ci.yml's `ui` job, but it is on the PR checklist and the release
build needs it.

- Contract changed (`app/src-tauri/src/contract/`)? Run
  `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app`, then `git status --short`: commit
  the regenerated samples. Without that, `samples_match_the_committed_file` fails in CI.
- Designer catalogue, lists, caps, parsers, Share format or ready-made items changed
  (`app/src/lib/designer/`)? Run `node scripts/gen-design-guide.ts` in `app/` and commit the
  `*.gen.json` files it writes for the MCP crate; `tests/designguide.test.ts` fails without that. A
  new field also needs a line in the script's field tables (it says which).
- Lock file changed? Run `scripts/gen-notices.sh` and commit `THIRD_PARTY_NOTICES.md`. New
  dependencies need a licence allowed in `deny.toml`.
- New workspace crate? Add its `Cargo.lock` entry to `release-please-config.json`; CI checks it
  ([docs/release.md](docs/release.md)).
- App feature `virpil` (off by default): links `starorg-plugin-virpil` and `hidapi`. CI builds it
  with warnings denied and runs its tests (the `Virpil feature (HID on)` step of the `rust` job,
  Windows included on `main`); `cargo deny` runs with `--all-features` so `hidapi` is checked. The
  default and `store` builds must never link `hidapi`: the `cli-deps` job fails if
  `cargo tree -p starorg-codex-app -e normal | grep hidapi` prints anything.
- Linux needs the WebKitGTK packages from the `Tauri system libraries` step in `ci.yml`.
- Windows: CI covers it. A local try under Wine is in [docs/windows.md](docs/windows.md)
  (throwaway `WINEPREFIX` only).
- Tests that need a real install are `#[ignore]` and read paths such as `STARORG_GAME_DIR`.
  They never run in CI. Do not un-ignore them.

## Commits and PRs

- Conventional Commits; release-please builds the changelog and version from them.
- Signed commits. The `main` ruleset rejects unsigned ones and blocks force pushes.
- No AI attribution: no `Co-Authored-By` trailers or "generated with" lines naming an AI tool.
- One topic per PR, PR template filled in ([.github/pull_request_template.md](.github/pull_request_template.md)).

## Rules that are easy to miss

- **`OUTPUT_VERSION`** (`crates/starorg-core/src/lib.rs`): bump it, and add a history line, when
  the generated text changes for the same inputs. That covers a new or changed enhancement, a
  changed setting default, a new built-in patch, or a fix in the text or merge. Do not bump it
  for releases that leave the output as it was. Users see `Stale (enhancer update)` after a bump.
- **Profile schema** (`PROFILE_SCHEMA` in `crates/starorg-core/src/state.rs`, now 4; schema 4 adds the 2.x
  `[devices]` table, parsed by the plugin host, never by the core):
  `[enhance]` is sparse. A save holds only the settings that differ from the preset
  (`Profile::sparse_over` in `enhance/profile.rs`), so new defaults reach users who never
  changed them. Never write a full `[enhance]` table. A schema change needs a migration in
  `Profile::migrate` (`state.rs`) and its tests. A new `[enhance]` key must be named in the release notes
  (builds older than the mission colour settings reject unknown keys; see "Profile compatibility" in
  [docs/release.md](docs/release.md)).
- **Patch files never contain CIG's prose.** Guards are keys or `expect_sha256` of the stock
  value ([PATCH.md](PATCH.md)).
- **No game data in the repo.** No game files, extracted data, `Data.p4k` contents, or exported
  assets. No real player data either: handles, GEIDs, character names or account ids from
  `Game.log` or anywhere else. Fixtures and screenshots use synthetic values.
- **The game install is read-only for development.** Tests use fake install trees (see
  `crates/starorg-cli/tests/common/mod.rs`) and synthetic stock files. Never run `apply`,
  `remove` or `restore` against a real install from an agent session.
- **No secrets.** `.env` and keys are git-ignored; keep it that way.
- **Big temp files go on disk.** On some dev machines `/tmp` is RAM-backed. Put scratch output
  in the repo's `.tmp/` (git-ignored) and point `TMPDIR` there for large test or build runs
  (`scripts/gen-notices.sh` uses `mktemp -d`).
- **Docs**: kebab-case names in `docs/`, wikilinks only in `docs/Home.md` (each with a
  plain link; `docs/README.md` is the plain-link index), frontmatter via `python3 scripts/obsidian_frontmatter.py` (see
  CONTRIBUTING.md).
