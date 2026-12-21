---
title: "Updates: check, install, signing"
tags: [docs]
updated: 2026-12-20
---

# Updates: check, install, signing

How StarOrg Codex finds and installs new versions. Design: spec sections 11 (network policy)
and 12 (release, updater); this note is the as-built reference and the owner's checklist.

## What the user sees

- **Settings -> Online and privacy -> Check for updates**, off by default. The setup wizard's
  **Preferences** step asks the same question (off unless switched on, with the same "what is
  sent" text); Apply saves it before setup runs and, if it was turned on, runs the first check.
  With it off the app requests nothing and keeps whatever it last knew.
- With it on: one check when the app starts, **at most once per 24 hours** (a failed check
  counts too), plus **Check now**. Turning the switch on runs the first check right away.
- A newer version shows a **banner above every screen**: "StarOrg Codex X.Y.Z is available",
  What's new (the release notes), Install and restart (where supported) or Download from the
  release page, **Skip this version** (that exact version only; a newer one shows again; Undo is
  in Settings), and X (hide until the next start).
- **Include pre-releases** (off): also offer `-beta`/`-rc` versions. **Release repository**
  (`voidput/starorg-codex`): any `owner/name` on github.com, for a public mirror.
- Problems are reported in Settings in calm words, never as an error dialog:

| Answer | Shown as |
|---|---|
| HTTP 404, 401, or 403 with rate left | "Can't see releases for <repo>: the repo is private, renamed or has no public releases yet." |
| HTTP 403 with `x-ratelimit-remaining: 0`, or 429 | GitHub's limit for checks without sign-in is used up |
| No HTTP answer (DNS, TLS, timeout) | "Can't reach GitHub: you look offline." |
| 5xx, not JSON, over 2 MiB | "GitHub's answer could not be read (HTTP n)." |

## What is sent (privacy)

- One `GET https://api.github.com/repos/<repo>/releases?per_page=30` per check
  (`crates/starorg-net/src/releases.rs`), over the OS TLS stack.
- Headers: `User-Agent: StarOrg-Codex/<version>`, `Accept`, `X-GitHub-Api-Version`. No token,
  cookie, account or install id. GitHub sees the IP address, as with any web request.
- Installing (below) fetches `latest.json` and the installer from github.com release assets,
  only after the user presses Install and restart.
- The CLI has no HTTP client and never checks. `starorg-codex version [--json]` prints the
  version and build details only.

## How a release is chosen

`app/src-tauri/src/update/mod.rs`:

- Drafts are ignored. A release counts as a pre-release when GitHub flags it **or** its tag has a
  semver pre-release part (`v0.3.0-rc.1`); those count only with Include pre-releases.
- Tags are `vX.Y.Z` (or `X.Y.Z`); other tags are ignored. Order is semver precedence
  (`0.10.0` > `0.9.0`, `0.2.0` > `0.2.0-dev3`, build metadata ignored).
- Offered only if newer than the running version. After updating, a saved "available" for the
  running or an older version reads as up to date.
- The release page link is built as `https://github.com/<repo>/releases/tag/<tag>`, never taken
  from the response, and opened only if it passes the `https://github.com/<repo>/releases/...`
  allowlist (`allowed_release_url`). It opens in the system browser from Rust; the webview has
  no opener, shell or updater permission.
- Release notes are reduced to plain text blocks in Rust (`update/notes.rs`): HTML tags and
  comments, images, link targets, emphasis markers, control and bidi-override characters are
  removed; at most 40 blocks of 400 characters. The UI shows them as text.
- State lives in `app-update.json` in the app data folder (repo, pre-release choice, last check
  time and result, skipped version). A broken file is a fresh start.

## In-app install

| Install | Updates |
|---|---|
| AppImage, Windows NSIS (and MSI) | In the app: download, verify the minisign signature against our key, install, restart (`tauri-plugin-updater`) |
| deb, rpm | Download only: "update it with your package manager or from the release page" ([linux](linux.md)) |
| Windows portable zip, built from source, CLI | Download only |
| Any build whose `updater-public-key.txt` is still the placeholder | Download only |
| Microsoft Store build (feature `store`) | Store only: never asks GitHub, never installs; asks the Microsoft Store whether an update is waiting ([below](#microsoft-store-build), [windows](windows.md)) |

The bundle type is the one Tauri stamps into the binary at bundling. The manifest used is the
checked release's own `https://github.com/<repo>/releases/download/<tag>/latest.json`, and the
install is refused if it names another version, or if the package's signature does not name that
same version (`requireSignedVersion` in `tauri.conf.json`), so an older signed package cannot be
passed off as a newer one.

## Microsoft Store build

The Store build (Cargo feature `store`) never asks GitHub and never installs anything: the
Store downloads and installs its updates. Why not GitHub: a GitHub release is usually out
before Store certification ends, so it would announce an update the Store cannot deliver yet.

- **Same switch and cadence** as the direct download: Settings -> Online and privacy -> Check
  for updates (off by default, also asked in the setup wizard), at most once per 24 h at start,
  plus **Check now**, plus once right after the app version changed (an old "waiting" is not
  carried over an update). No pre-releases, repository or skip.
- **What it asks:** Windows' Store API for packaged apps, `StoreContext.
  GetAppAndOptionalStorePackageUpdatesAsync` (`app/src-tauri/src/update/store_probe.rs`,
  `cfg(all(windows, feature = "store"))`). It only lists waiting package updates; the app never
  calls the download or install methods and requests no Windows dialog. As Microsoft requires
  for packaged desktop apps, the `StoreContext` is given the main window
  (`IInitializeWithWindow`) first. What Windows and the Store send for the question is up to
  them; the app adds nothing. Windows itself limits real checks to one per 30 minutes and ten
  per day (beyond that it returns the last known answer).
- **Answers:** waiting = banner and Settings line "An update is waiting in the Microsoft
  Store." with **Open Microsoft Store** (`ms-windows-store://downloadsandupdates`, an allowlisted
  `open_link` target like the footer links); none = "Up to date (Microsoft Store)."; could not
  tell (no package identity, i.e. a `--features store` binary run unpackaged; offline; Store
  missing or broken; no answer within 30 s) = the plain note "Updates come from the Microsoft
  Store.", never an error. The Store reports no version number and the app shows none.
- **Why it could not tell:** only Activity says, once per check: "Update check: the Microsoft
  Store could not tell (Windows error 0x........)" when Windows returned an error code (no code
  for a timeout or when the window is not ready yet). `0x80073D54` = no package identity
  (unpackaged run). `0x80070578` (`ERROR_INVALID_WINDOW_HANDLE`) = Microsoft's page for the
  query names two causes: not called on the UI thread, or no owner window set. The app sets
  the owner window but asks from a worker thread so the window never waits on the Store; if a
  real packaged run reports this code, the query has to move to the UI thread.
- **Right after a Store update:** the version change makes the app ask again at once, but
  Windows answers at most one real check per 30 minutes with the last known status. Restarted
  within 30 minutes of the previous question, the new version can still hear "waiting" (now
  saved for the new version) until the next daily check or **Check now** after the 30 minutes.
- State: the same `app-update.json`, plus the app version the Store answer was for.

## Signing setup (owner, once)

Never commit the private key. Nothing in this repo generates one.

1. `cd app && npx tauri signer generate -w ~/.tauri/starorg-codex.key` and choose a password.
   It prints the public key and writes `~/.tauri/starorg-codex.key` (private) and `.key.pub`.
2. Store the private key file content and the password in 1Password (losing them ends updates
   for every existing install).
3. GitHub repo -> Settings -> Environments -> `release` -> Environment secrets: add
   `TAURI_SIGNING_PRIVATE_KEY` (the private key file's content) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Replace the single line in `app/src-tauri/updater-public-key.txt` with the public key (the
   base64 text starting `dW50cnVzdGVkIGNvbW1lbnQ6`) and commit it. The app reads it at compile
   time; release.yml merges it into the Tauri config. Also replace `UPDATER_PUBKEY` in
   `scripts/install-linux.sh` (same base64 text; `scripts/install-linux.sh --app` verifies the AppImage
   against it) - the `release scripts` job in ci.yml fails if the two differ.
5. The next release: the Release workflow's "Updater signing" step reports enabled, the AppImage
   and Windows installers get `.sig` files, and `latest.json` is uploaded. Without the secret or
   the key the step prints a notice and releases build exactly as before.

`tauri.conf.json` carries a placeholder `plugins.updater.pubkey` (the plugin needs the field) and
`bundle.createUpdaterArtifacts: false`; release.yml overrides both only when signing is on.

## Release location (spec Q1)

`voidput/starorg-codex` is public, so the default **Release repository** works as is: anyone can
read its releases and download the assets without signing in, and in-app install can fetch the
installer and its `.sig`. The repo was named `voidput/starorg-strings` before 0.3.0; a saved
Release repository with that old name reads as the default from 0.3.0 on (`LEGACY_REPO` in
`update/mod.rs`), because GitHub's redirect would leave release links that do not match the
checked repo. A fork or mirror works by setting **Release repository** to its `owner/name`.

## Testing

- `cargo test -p starorg-codex-app update::` (fake HTTP layer and clock): semver and
  pre-release rules, 24 h throttle, skip, repo prefs, error mapping, notes sanitising, URL
  allowlist, file state. `--test real_backend update_check` runs the real backend against a
  scripted GitHub. No test touches the network; `cargo test -p starorg-net -- --ignored` has one
  real request against a public repo.
- Contract samples include `update_status`, `check_for_updates`, `check_for_updates_failed`
  and `check_for_updates_store` (Rust mock, fixed version 0.1.0 and clock). `npm test` checks
  the banner and Store wording over them.
- Renders: browser mock with `?update=available|failed|skipped|store|store-waiting|store-current|store-unknown`
  (`&notes=1` opens What's new).
- Store build: the `store_*` tests in `update::tests` run everywhere over a fake Store (the
  three answers, the switch and 24 h cadence, never a GitHub request or an install, a stale
  "waiting" dropped after an update, no window = could not tell). CI's "Store flavour" step on
  windows-latest compiles and lints the real Windows call (`--features store`) and runs
  `cargo test --features store --lib update`. The real Store answer can only be checked by hand
  on a Store install ([windows-test-checklist](windows-test-checklist.md)).
