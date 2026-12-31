---
title: CI and security checks
tags: [ci, security]
updated: 2026-12-31
---

# CI and security checks

Workflows live in `.github/workflows/`. Every `uses:` is pinned to a full commit SHA with the version in a trailing
comment; Dependabot (`github-actions`) moves the SHA and comment together. Each workflow sets least-privilege
`permissions` (top-level `contents: read`, escalated per job only where needed) and a concurrency group.

| Workflow | Triggers | Jobs |
|---|---|---|
| CI (`ci.yml`) | PR, push `main`/`dev` | `rust` (fmt, clippy, tests on Linux + Windows, release worker test, Tauri crate checks, the `relay`, `virpil` and `sandbox` features), `deny` (cargo-deny, all checks, `--all-features`), `cli-deps` (CLI tree has no GTK/HTTP, and the release CLI checks for the static musl target with no OpenSSL), `ui` (lint, check, unit tests in `app/`), `notices` (`THIRD_PARTY_NOTICES.md` up to date; warning only, so Dependabot lock bumps stay green), `notify` |
| Security (`security.yml`) | push `main`, PR, weekly Mon 06:17 UTC, manual | `codeql` (rust, javascript-typescript, actions; `security-and-quality`; `build-mode: none` so no GTK build), `cargo-audit` (RustSec advisories via cargo-deny, `--all-features`), `npm-audit` (`app/`: prod moderate+, all high+), `dependency-review` (PRs, fails on high+), `secrets` (gitleaks, full history of the checked-out ref; see [Secret scan scope](#secret-scan-scope)), `notify` |
| Scorecard (`scorecard.yml`) | push `main`, weekly Mon 06:41 UTC, manual | OpenSSF Scorecard; publishes the score and uploads SARIF to Code scanning. Never fails the build |
| Notify Discord (`notify-discord.yml`) | `workflow_call` only | Posts a failure, recovery or release embed to the branch's Discord webhook; see [Discord notifications](#discord-notifications). GitHub-hosted runner only (public repo: never self-hosted) |
| Release (`release.yml`) | push `main` | release-please + build matrix, `notify-release`; see [release process](release.md) |
| Issues (`issues.yml`) | `workflow_call` from Release, daily 06:17 UTC, a new comment | Closes issues that are done; see [Issues that close themselves](#issues-that-close-themselves) |

Two `rust` and `cli-deps` details for the 2.x plugin framework: `cli-deps` also fails when the CLI
or `starorg-mcp` tree reaches `starorg-signals`, `starorg-plugin-api`, `starorg-plugin-host` or
`starorg-devices` (and `crates/starorg-cli/tests/no_http.rs` says the same locally); the Microsoft
Store flavour's test line is `cargo test --locked --features store --lib -- update plugins`, so the
graph test of the compiled-in plugins (`plugins::tests::compiled_in_manifests_are_valid`) runs in
that flavour too.

The `relay` app feature (the telemetry relay) is in no shipped build since 2.3. The Tauri crate
checks cover the app without it; its own `rust` step, `With the relay`, runs clippy with warnings
denied and the app lib tests with `--features relay`, until the code moves to
[its own plugin](plans/specs/relay-plugin.md). `Without LAN view, the overlay and the relay` keeps
`--no-default-features` clean.

The `virpil` app feature (device lights, off by default and in no shipped build) has its own
`rust` step, `Virpil feature (HID on)`: clippy with warnings denied over `starorg-codex-app`,
`starorg-devices` and `starorg-plugin-virpil`, then the app lib tests, then the two crates' tests
(`starorg-devices/hid`, `starorg-plugin-virpil/hid`). It runs wherever `rust` runs, so on Windows
too for PRs into `main` and pushes to `main`, which is where the Windows HID backend gets built.
The `#[ignore]` hardware tests never run. `deny` and `cargo-audit` pass `--all-features`, since a
plain run does not see `hidapi`. `cli-deps` also fails if the default or `store` app tree holds
`hidapi`. Local: the `virpil` lines in [AGENTS.md](../AGENTS.md#gates-what-ci-runs).

The `sandbox` app feature (plugins from a file) is in `default` since 2.3, so the `Tauri crate checks`
step lints and tests it, `Store flavour` lints it for the Store, and `--no-default-features` keeps the
app without it building. On Windows these are the only steps that build SQLite with MSVC and test the
free-space reading on a real disk.

## Discord notifications
`notify` jobs in CI and Security, and `notify-release` in Release, call `notify-discord.yml`. They never run on
PRs, and branches other than `main` and `dev` post nothing.

| Event | Branch | Posts | Webhook (first one set) |
|---|---|---|---|
| CI push / Security push, schedule or manual run fails | `main` | red "CI failed" | `DISCORD_RELEASE_WEBHOOK_MAIN`, `DISCORD_CI_WEBHOOK` |
| same | `dev` | red "CI failed" | `DISCORD_RELEASE_WEBHOOK_DEV`, `DISCORD_CI_WEBHOOK` |
| a green run whose previous run (same workflow, same branch) failed | `main` / `dev` | green "CI recovered" | as above for the branch |
| a green run after a green run | any | nothing | - |
| release-please publishes a release | `main` | blue "Released vX.Y.Z" with the release link | `DISCORD_RELEASE_WEBHOOK_MAIN`, `DISCORD_CI_WEBHOOK` |
| anything with no webhook set for the branch (forks too) | any | nothing (logged as skipped) | - |

Security only runs on `main` (push, the weekly schedule) plus manual runs, so `dev` sees CI only. "Previous run"
ignores PR, cancelled and skipped runs; a successful re-run of a failed attempt also counts as a recovery. If the
run-history lookup fails, the recovery post is skipped with a warning rather than failing a green run. The release
post goes out as soon as the release exists; assets keep uploading from the build jobs for a while after.

Set up a webhook: in Discord, Server Settings > Integrations > Webhooks > New Webhook, pick the channel, Copy
Webhook URL. Then store it as a repo secret (`gh` prompts for the value, so it never lands in shell history):
```sh
gh secret set DISCORD_RELEASE_WEBHOOK_DEV -R voidput/starorg-codex
gh secret set DISCORD_RELEASE_WEBHOOK_MAIN -R voidput/starorg-codex
gh secret list -R voidput/starorg-codex   # names only
```
The URL is a credential: anyone holding it can post to the channel. Workflows pass it only through an env var and
never print it; to rotate, delete the webhook in Discord and set the secret again.

## Issues that close themselves

- **A merged pull request** closes the issues it names with `Fixes #12` (GitHub's own; `Refs #12` closes nothing).
- **A release** closes the open issues labelled `next release`, with a link to it, once its files are up. Put the label
  on when the work is merged but should only count as done once players have it. A prerelease closes nothing. The run's
  summary also lists open issues that the release's commits name, for a look by hand: they are never closed by it.
- **A question without an answer:** `needs info` closes an issue as not planned after 30 days with nothing new. A comment
  by whoever opened the issue takes the label off.

Issues without one of the two labels are left alone. Script: `scripts/close-issues.sh`, test:
`scripts/tests/close-issues.test.sh` (CI job `release scripts`).

## Dependabot
`.github/dependabot.yml`: weekly (Monday) cargo (`/`), npm (`/app`) and github-actions (`/`). Minor/patch are grouped
per ecosystem, so CI and Security run once per batch; limit 5 open PRs each. `tauri`/`tauri-*` crates and
`@tauri-apps/*` npm packages form their own group so the Rust crate and JS API bump in lockstep.

Deferred majors (each has a targeted `ignore` in `dependabot.yml`; drop it when revisiting):
- `typescript` >= 7 (deferred 2026-11-15, 1.0.0 dependency pass). TypeScript 7 is the native (Go) compiler and
  ships no JS compiler API: the npm package's main export is only its version. `svelte-check` 4.7.8, which
  `npm run check` and CI use, loads that API and declares `typescript: ^5.0.0 || ^6.0.0`; with 7.0.2 installed
  it crashes on start. Revisit when svelte-check (or the Svelte language tools) support TS 7. 6.x stays allowed.

## Secret scan scope
The `secrets` job (`gitleaks (full history)`, pinned gitleaks 8.30.1) scans the full history reachable from the
checked-out commit, not every branch. Bare `gitleaks git` runs `git log -p -U0 --full-history --all
--diff-filter=tuxdb`, and `--all` plus a `fetch-depth: 0` checkout (which fetches every branch and tag) made the
`main` run scan `dev`'s history with `main`'s `.gitleaks.toml`/`.gitleaksignore`, failing on test fixtures whose
allowlist entries exist only on `dev`. The job now passes `--log-opts '--full-history --diff-filter=tuxdb HEAD'`
(`--log-opts` replaces the default set, so the other two options are restated), on every event:

- push `main`, weekly schedule and manual runs scan `main` with `main`'s config.
- A PR scans the history of its merge commit (base plus the PR branch) with the config in that tree, so a PR that adds
  fixtures and their allowlist entries together passes.
- Trade-off: a branch with no PR is not scanned until it has one. Secret scanning and push protection (below) still
  cover every push.

## Secrets
| Secret | Required | Use |
|---|---|---|
| `DISCORD_RELEASE_WEBHOOK_MAIN` | optional | Discord webhook for `main`: failures, recoveries, releases |
| `DISCORD_RELEASE_WEBHOOK_DEV` | optional | Discord webhook for `dev`: failures, recoveries |
| `DISCORD_CI_WEBHOOK` | optional | fallback for either branch when its own secret is unset; none set means no notification |
| `GITHUB_TOKEN` | automatic | dependency review, CodeQL (gitleaks runs as the pinned CLI, no token or licence) |
| `TAURI_SIGNING_*` | handled elsewhere | release signing, see [release process](release.md) |

## Repo settings to enable (manual)
- Security -> Code security: Dependabot alerts and Dependabot security updates on.
- Secret scanning and push protection on.
- Private vulnerability reporting on (see `SECURITY.md`).
- CodeQL default setup OFF: `security.yml` is the advanced setup, and both together conflict.
- `main` ruleset (set 2026-11-17): signed commits, no force push or deletion, changes only through a
  PR with 1 approval and these checks passing: `rust (ubuntu-latest)`, `rust (windows-latest)`,
  `ui (app/)`, `deny`, `third-party notices`, `CLI has no GTK or HTTP client`,
  `gitleaks (full history)`, `cargo audit (RustSec via cargo-deny)`. Repository admins may bypass
  on a PR only (solo merges, and release-please PRs, which get no CI runs from `GITHUB_TOKEN`); a
  `Release-As:` commit therefore goes through a PR too. Renaming a CI job means updating the
  ruleset's check list.
- Optional: add the Discord webhook secrets ([Discord notifications](#discord-notifications)).

## Scorecard

`scorecard.yml` publishes results (badge in the README). Known advisories in transitive
dependencies with no fix (the D-Bus stacks of keyring's Secret Service backend and Tauri's
single-instance plugin, StarBreaker's UI renderer) are listed with reasons in both `deny.toml`
and `osv-scanner.toml`; review them on every Tauri, keyring or StarBreaker bump. The release workflow's blocking `audit` job and `checksums` asset guard are in [release](release.md#release-gates). Releases carry an SLSA provenance bundle
(`starorg-codex-vX.Y.Z.intoto.jsonl`, from `actions/attest-build-provenance` over SHA256SUMS).

## Fuzzing

`fuzz/` holds cargo-fuzz targets for the parsers that read files users hand the app:
`global_ini`, `fleet_import`, `smart_citizen_export`. `fuzz.yml` runs each for 5 minutes weekly
(and 1 minute on PRs touching those parsers); a crash fails the run and uploads the input. Locally:
`cargo +nightly fuzz run global_ini -- -max_total_time=60` in `fuzz/`.

## Local
```sh
cargo deny --workspace --all-features check
(cd app && npm audit --omit=dev --audit-level=moderate && npm audit --audit-level=high)
uvx --from actionlint-py actionlint
```

Tests as root (a root container, some CI images) or in an elevated Windows shell: the CLI, the
app, hook edits, the telemetry switch and the file owner check all refuse to run elevated, so
set `STARORG_TEST_ALLOW_ELEVATED=1` (the Windows CI job does) and run the workspace
(`cargo test --workspace`), not one crate: only the dev-dependencies turn on the `test-hooks`
feature that reads it, so `cargo test -p starorg-core` alone never does.
`STARORG_TEST_FORCE_ELEVATED=1` (same feature) does the opposite, for the refusal tests.
