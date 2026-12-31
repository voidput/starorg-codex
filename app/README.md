# StarOrg Codex app (`starorg-codex-app`)

Tauri 2 shell (`src-tauri/`, a workspace member) with a Svelte 5 + Tailwind 4 +
shadcn-svelte frontend (`src/`). Design tokens: spec section 9.2, in `src/app.css`.

```sh
cd app
npm ci
npm run tauri dev                        # hot-reload window (vite on 127.0.0.1:1420)
npm run tauri build -- --no-bundle       # release binary: <target>/release/starorg-codex-app
npm run check                            # svelte-check
npm test                                 # node --test: apply outcomes, message catalogue
cargo test -p starorg-codex-app        # gpu, contract and IPC tests (mock runtime), real backend on a fake install
```

- `--safe-gpu` forces `WEBKIT_DISABLE_DMABUF_RENDERER=1` and `WEBKIT_DISABLE_COMPOSITING_MODE=1`.
- `--minimized` starts without showing the window, once (in the tray, or minimized to the taskbar
  when there is no tray; Settings -> Window, `src/tray.rs`).
- The NVIDIA/WebKitGTK workaround (spec 10.4) lives in `src-tauri/src/gpu.rs`; programs the app
  starts must use `gpu::clean_command` so they get the user's original environment.
- A release `cargo build --workspace` needs `app/dist` (run `npm run build` first); debug builds
  and `cargo test` do not.
- Icons in `src-tauri/icons` are generated from `public/logo.png` (StarOrg Tools logo, 256 px
  source) with `npx tauri icon public/logo.png -o src-tauri/icons`.

## Command contract and backends (issue #15)

- **One contract:** `src-tauri/src/contract/` — `types.rs` (every request/response), `mod.rs`
  (`Backend` trait, one `#[tauri::command]` per method, `COMMAND_NAMES`), `schema.rs` (preset
  profiles and stat line / tag element labels, shared by both backends).
- **Real backend (default):** `contract/real/` over `starorg-core` and `starorg-data`, the same
  core calls as the CLI (one apply, one status, the same locks and data folder). Extraction runs
  in a child process: the app binary itself, started as `starorg-codex-app extract-worker`
  (`lib.rs::worker_main`). Native dialogs (install folder, owned-blueprints export, patch import and
  export, diagnostics save) are opened from Rust through `tauri-plugin-dialog`; the webview has
  no dialog permission and never sends a path. The core has no cancellation points inside an
  apply, so jobs report `cancellable: false`. StarOrg Tools sign-in (OAuth with PKCE) and
  blueprint pull/push are built (`contract/real/starorg.rs`); they return `network-off` while
  the switch is off and `not-implemented` only when the host has not enabled sign-in for this
  app yet ("Nothing was sent"); nothing is faked.
  "Check for updates" is built (`src/update/`, [docs/updates.md](../docs/updates.md)): the
  GitHub releases list through `starorg-net`, the banner, skip, in-app install via
  `tauri-plugin-updater` from Rust (AppImage/NSIS/MSI with a real key). "Download published LIVE
  builds for Diff" is built (Developer mode's Datasets/Diff only, `contract/real/dev.rs`); apply
  never uses published data. Not read yet: `safe_gpu`, and
  `discover_installs(deep)` (same scan either way). Running setup again keeps a set-up
  channel's profile and setup time; only new channels get the chosen preset.
  `cargo test -p starorg-codex-app --test real_backend` runs it against a synthetic install
  in a temp folder; `-- --ignored print_real` prints this machine's overview (read only).
- **Mock backend:** `contract/mock.rs` (`MockBackend`: synthetic, stateful, no disk or network),
  compiled for tests and behind the non-default feature `mock-backend` for the window
  (`cargo run -p starorg-codex-app --features mock-backend`).
- **Plugins half:** `contract/plugins.rs` (`plugins_list`, `plugin_set_enabled`, `plugin_retry`,
  `plugins_audit`, the `plugins` event) over one `starorg-plugin-host` host per backend: the real
  backend registers the built-ins of `src-tauri/src/plugins/` (Live telemetry, the bridge, the MCP
  server, the relay, Joystick slots; thin wrappers over the switches Settings uses), the mock (`contract/mock_plugins.rs`)
  runs the same host over scripted plugins, one per state, for the samples. UI:
  `components/settings/PluginsSection.svelte`, words in `lib/plugins.ts`; `?plugins=none|error`
  in the in-browser mock.
- **TS mirror:** `src/lib/contract/` — `types.ts`, `client.ts` (`api.*`, `ContractError`,
  transport chosen at runtime: Tauri inside the window, the in-browser mock otherwise or with
  `?backend=mock`), `mock.ts` (seeded from `samples.gen.json`; a lazy chunk the Tauri window
  never loads unless `?backend=mock`).
- **Drift checks:** `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app` rewrites
  `samples.gen.json` from the Rust mock; `npm run check` type-checks it against `types.ts` in both
  directions (`samples.check.ts`). Rust tests also compare every string union and the command
  list with the TS files.
- **Browser-only dev:** `npm run dev` (or `npm run build && npx vite preview`) runs the whole UI on
  the mock. URL switches: `?wizard=<install|channels|source|enhancements|prefs|review|apply>` opens the
  setup wizard at a step, `?state=ready` starts with LIVE applied, HOTFIX behind a game update,
  backups, two overrides and launch-hook history (`&starorg=1` also signs in to StarOrg Tools),
  `?theme=dark|light`, `?delay=<ms>` per mock job step,
  `?screen=<home|enhancements|strings|patches|blueprints|ships|backups|activity|settings>` (the dev
  screens `explorer|datasets|diff|files` need `&dev=1`; `&dev=open` also loads the Explorer types),
  `?update=available|failed|skipped|store` (update banner / Settings states, `&notes=1` opens the notes),
  `?screen=telemetry&telemetry=missions` (Live telemetry with Game.log events and Missions on;
  `&missions=empty|busy|bad` for the Missions panel's states). States for
  renders take channel names: `&running=LIVE`, `&interrupted=LIVE`, `&foreign=LIVE`,
  `&builderr=LIVE`, `&nobackups=LIVE`; also `&channels=5`, `&installs=0`, `&fail=overview`,
  `&log=empty`, `&accent=amber&palette=black`.
- **Outcomes, not errors:** M1 returns guards and refusals as a report (`skipped` + `reason`,
  `needs-decision`, `up-to-date`, `failed`), so every apply / remove / undo / restore goes through
  `app.write()` and `src/lib/outcome.ts`; `Err(AppError)` is only for calls that could not run.
- **Profile = M2's `enhance::Profile`:** field for field, plus `preset` and `patches_disabled`;
  `profile_schema` gives the labels for the core's line and tag element ids. Rule names are M1's
  `validate::Rule::name()`. `contract::tests::contract_matches_core_names` compares both with the
  core sources (skipped until they are in the workspace, or set `STARORG_CORE_SRC`).
- **Copy:** words for core values (rule names, stale reasons, hook log prefixes) live in
  `src/lib/messages.ts`; the raw value stays in a mono detail line.
- Keyboard: Ctrl/Cmd+K command palette, Alt+1..9 screens (Settings is
  Alt+9, or Alt+0 with Developer mode on, when Alt+9 opens the Explorer), arrows in the sidebar, channel
  switcher and Enhancements categories; Strings grid: arrows, Page Up/Down, Home/End, Enter opens
  a key; Tag Builder: Alt+Left/Right moves a focused part. Escape leaves the wizard (with a guard
  once choices were made) and closes sheets and dialogs.

## Screens (spec 9.4)

Home, Enhancements, Strings, Patches, Blueprints, Ships, Backups, Activity, Settings, and with
Settings -> Advanced -> Developer mode on the Dev group (Explorer, Datasets, Diff, Files;
Datasets and Diff through Ctrl+K), all on the contract (`src/lib/nav.ts`). Shared pieces in `src/components/common/` (Sheet, ActionDialog, ToneBadge, StringDiff,
SelectField, Stat). Override rule checks run as you type (`src/lib/validate.ts`, spec 7.3); the
backend's `set_override` stays the authority. `cargo test` also checks every theme x palette x
accent in `src/app.css` for 4.5:1 text and 3:1 UI contrast (`src-tauri/src/contrast_tests.rs`).

## Headless checks

Never open a window: run `npm run build && npx vite preview --host 127.0.0.1 --port 4317`, then
with a `playwright-core` and its headless Chromium (`PLAYWRIGHT_CORE=/path/to/playwright-core`,
not a project dependency):

```sh
node scripts/render-screens.cjs   # every screen, dark + light, 1280x800 + 1024x700 -> ../.tmp/renders/m3-screens
node scripts/render-wizard.cjs    # wizard steps -> ../.tmp/renders/m3-wizard
node scripts/render-panel-list.cjs --out <folder>  # the Designer's lists of panels: search, groups, filters, keys (starts its own Vite)
node scripts/keyboard-check.cjs   # grid, sheet, tag builder, dialogs by keyboard
node scripts/keyboard-wizard.cjs  # the wizard end to end by keyboard
node scripts/keyboard-palette.cjs # Ctrl+K finds and opens each kind; Referenced by
```

`RENDER_DIR` and `BASE_URL` override the output folder and server. Render scripts also report
page errors and horizontal overflow.
