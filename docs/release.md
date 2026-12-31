---
title: Release process
tags: [release, ci]
updated: 2026-12-30
---

# Release process

Spec section 12 is the design. This note covers how the files fit, version handling, secrets
and the throwaway dry run (first done for v0.0.1 in M0; still the way to test a config change).

## Files

- `.github/workflows/ci.yml`: fmt, clippy `-D warnings`, `cargo test --workspace --locked` on Ubuntu and Windows,
  release-mode worker test, `cargo deny`, CLI dependency check (no GTK/HTTP), UI checks, and a
  `THIRD_PARTY_NOTICES.md` freshness check (warning only).
  The Tauri and UI steps are guarded on `app/src-tauri/Cargo.toml` / `app/package.json` (both exist, so they always run).
- `.github/workflows/release.yml`: on push to `main`, release-please; on `release_created`, the CLI
  matrix (musl tar.gz, Windows zip, each with `LICENSE` and `THIRD_PARTY_NOTICES.md`), the Tauri matrix (Windows NSIS+MSI, Linux AppImage+deb+rpm, `latest.json`),
  SLSA attestations, the `store` job (unsigned `.msix` for Microsoft Store submission, only with
  the `MSIX_*` variables), then a `SHA256SUMS` upload (which no longer waits on a successful store job).
- `scripts/gen-notices.sh` (`about.toml`, `scripts/notices/`): `THIRD_PARTY_NOTICES.md`, the license
  texts of every shipped Rust crate (cargo-about) and frontend npm package. The release's `notices`
  job regenerates it from the release commit, uploads it as a release asset and passes it to the
  `cli`, `app` and `store` jobs (CLI archives, the app's Footer > About, installer resources).
- `.github/actions/windows-signing`: Azure Artifact Signing for the NSIS/MSI installers and the
  Windows CLI exe, only when the `AZURE_*` secrets and variables exist ([windows](windows.md#code-signing)).
- `app/scripts/msix.ts`: writes `AppxManifest.xml` and stages the Store package
  (`app/tests/msix.test.ts`, golden `app/tests/fixtures/AppxManifest.golden.xml`).
- `release-please-config.json`, `.release-please-manifest.json`: version (`0.3.0` at the time of writing), tags `vX.Y.Z`,
  minor bumps before 1.0.

## Release gates

- `audit` runs `npm audit --omit=dev --audit-level=moderate` before anything is built. release-please has
  already tagged and published the release by then, so a red `audit` leaves a release with no assets: bump or
  fix the dependency, then re-run the failed jobs of that run.
- All `npm ci` calls in the workflow use `--ignore-scripts` (the lockfile's only install script is
  `fsevents`, macOS only); every checkout sets `persist-credentials: false`.
- `checksums` downloads the release and runs `scripts/check-release-assets.sh` on the files on disk before
  hashing: the release must hold exactly the names the workflow publishes for that version (fixtures in
  `scripts/tests/check-release-assets.test.sh`, run by CI). A hand-uploaded or renamed asset fails the job;
  delete it from the release and re-run. A new installer type needs an entry in the script.
- Not covered: replacing a published asset with another file of the same name (`--clobber`). Closing that
  needs per-job manifests as workflow artifacts; not done.

## Version handling (known weak spot)

Root `Cargo.toml` is a virtual workspace, so release-please's `rust` strategy has no `[package]` to read.
Config uses `release-type: simple` with extra-files that bump, together:

- `Cargo.toml` `$.workspace.package.version`
- `Cargo.lock` entries for every workspace member: `starorg-core`, `starorg-data`, `starorg-gamedata`, `starorg-net`,
  `starorg-mcp`, `starorg-cli`, `starorg-codex-app`, and the 2.x crates (`starorg-signals`,
  `starorg-plugin-api`, `starorg-plugin-host`, `starorg-devices`, ...; `release-please-config.json`
  is the list). Filter on `@.name.value`, not `@.name`: release-please's TOML parser wraps
  each value in a tagged object, so `@.name=="x"` silently matches nothing ("No entries modified").
- `app/package.json` `$.version`, `app/package-lock.json` `$.version` and `$.packages[''].version`

**Adding a workspace crate means adding its `Cargo.lock` entry here**, or the release PR breaks every
`--locked` step. Check locally before pushing a config change: clone into `.tmp/`, install
`release-please` there, run its `GenericToml`/`GenericJson` updaters over each extra-file with version
`0.0.1`, then `cargo metadata --locked` and `npm ci --dry-run` in the clone (done 2026-11-14 with
release-please 17.11.2 with the 8 entries of the time, both checks pass; the config now has 11
  extra-file entries, 7 of them `Cargo.lock` crates).

`tauri.conf.json` must omit `version`; Tauri then reads the inherited `version.workspace = true`.
If the `simple` + extra-files route fails the dry run, fall back to `rust` with a `[package]`-bearing root
or a small bump script run in the release PR.

## Profile compatibility across versions

`profile.toml` `[enhance]` gains keys over time (0.2.x: the mission colour settings and
`colour_test`). Builds up to and including the one before the colour settings refuse any key
they do not know (`deny_unknown_fields`): opening a profile saved by a newer build in such an
older build fails with "profile: unknown field ...", and apply stops. Release notes for a
version that adds `[enhance]` keys must say so ("going back to an older version: reset the
Enhancements settings or delete the new keys from profile.toml").

From the colour settings on, unknown `[enhance]` keys are **ignored with a warning**
(`profile-unknown-key` in apply and `build` reports); known keys are still validated and a
bad value is still an error. So later additions read in this and newer builds.

Profile schema 4 (2.x device lights) adds a `[devices]` table with its own `format`. A 1.x
build reads a schema-4 file without complaint (it reads only `schema`, `preset` and
`[enhance]`), shows no lights, and on save writes `schema = 3` and keeps `[devices]` as an
unknown table. Back on 2.x the step from 3 to 4 only raises the number, so the lights come back.
Release notes for the first 2.x build with device lights must say that going back to 1.x keeps
the lights in the file but shows none.

Device lights add one `config.toml` key, `[experimental] devices` (the switch of Virpil LEDs,
off by default and stored as no key when off); a 1.x build ignores it. They ship behind the app
feature `virpil`, off by default: a release built without it shows "Device lights are not part
of this version". Release notes for the first build that turns the feature on must say: the
experimental switch, that Virpil lights do nothing until device support is measured in (while
`Layout::MEASURED` is `None`), the udev step on Linux, that nothing is written to a device's
stored profile, and that the Store build has no device lights yet.

The Plugins list (2.x, [plugin host spec](plans/specs/v2-plugin-host.md)) moves no setting and
adds no key: Live telemetry, the bridge and the MCP server keep `[experimental] telemetry`,
`[bridge] enabled` and the MCP server's unsaved switch, so a 1.x `config.toml` works unchanged in
both directions and nothing is migrated. No profile schema change and no `OUTPUT_VERSION` change
come with it. Release notes for the first 2.x alpha with the list say so in one line: "Plugins
list in Settings > Advanced; Live telemetry, the telemetry bridge and the local MCP server are
built-in plugins with the same switches as before; no setting moved."

The update from 1.13 is tested with a profile the released 1.13.0 wrote with every setting used
(`app/src-tauri/tests/fixtures/update-1.13`, `a_1_13_profile_keeps_everything_and_nothing_new_is_on`):
nothing is lost, only what was on is on, and relay sharing stops. On 2026-12-24 the real 1.13.0 also
opened what 2.0 left and gave the same answers, except that relay sharing stayed off.

The telemetry relay is in the default build of 2.0 to 2.2 only (the installers and the Store package; the
1.x releases left it out, and so does 2.3: it is off in `default`, still tested with
`--features relay`, and returns as a [separate plugin](plans/specs/relay-plugin.md)). Plugins
from a file (feature `sandbox`) are in `default` since 2.3; the Store build compiles them and takes
none. Release notes for 2.3 ([text](release-notes-2.3.0.md)) must say, in these words or shorter:

- The Telemetry relay left the app and returns as a separate plugin, which is not out yet. Sharing
  and See my team stop with this update.
- Your relay settings and sign-in stay on your PC, unused; 2.2 finds them if you go back. Team parts
  stay in your cockpits and say what they need.

Release notes for 2.0 must say, in these words or shorter:

- New: share chosen live telemetry with a relay your team runs (Settings > Add-ons > Plugins >
  Telemetry relay). Off until you turn the plugin on, set it up and start sharing.
- Whoever runs the relay and everyone in the room can read what you share, your Discord user id
  and the name the relay shows. Other players' names, your wallet and ids are never sent.
- `starorg-codex://relay/join` links work again: they fill in the setup, turn the plugin on if it is
  off, and start nothing.
- Sharing left on in 1.x is off after the update; the app asks once whether to start it again. The
  sign-in, password and choices are kept.

## Release notes by hand

release-please writes the changelog from commit titles. A release that needs words for players has
them in `docs/release-notes-<version>.md`, between `<!-- notes start -->` and `<!-- notes end -->`:
[2.0.0](release-notes-2.0.0.md). Go through its check list, put the text above the list in
the release pull request's `CHANGELOG.md` entry, and after publishing check that the GitHub release
starts with it (the app's **What's new** reads that body, 40 lines at most). release-please rewrites
its pull request on every push to `main`: add the text last, right before merging, or edit the
published release.

`feat!:` or `BREAKING CHANGE:` since 1.13.0 is what makes release-please pick 2.0.0
(`feat(plugins)!: built-in plugin ids move ...` has it). Check the version in the pull request's title.

## Secrets and variables

The signing secrets (the updater key and password, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`,
`AZURE_TENANT_ID` and the four `MS_STORE_*` secrets) are environment secrets of the **`release`**
environment (Settings > Environments), which only `main` may use and which needs the owner's
approval. Only the `cli`, `app` and `store` jobs name that environment, so no other workflow run
or branch can read them. Do not add them as repository secrets. Variables and the Discord
webhooks stay repository-wide.

`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (updater key; lose it and installs stop updating).
Optional: without them (or with the placeholder in `app/src-tauri/updater-public-key.txt`) releases build
without `.sig`/`latest.json` and the app offers download only. Key setup: [updates](updates.md).
Repo setting: Actions may create PRs. The repo is public, so anyone can check a download with
`gh attestation verify <file> -R voidput/starorg-codex`.

Windows extras, all optional (setup steps in [windows](windows.md)):

| Name | Kind | For |
|---|---|---|
| `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID` | secrets | Artifact Signing app registration |
| `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` | variables | Artifact Signing account and certificate profile |
| `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER`, `MSIX_PUBLISHER_DISPLAY_NAME` | variables | Store package identity (Partner Center -> Product identity) |
| `MS_STORE_SUBMIT` (`true`), `MS_STORE_ID` | variables | Optional draft submission with the msstore CLI |
| `MS_STORE_TENANT_ID`, `MS_STORE_SELLER_ID`, `MS_STORE_CLIENT_ID`, `MS_STORE_CLIENT_SECRET` | secrets | Partner Center API, only with `MS_STORE_SUBMIT` |

Each missing group gives a notice in the run and leaves that part out; a release never fails for
lack of signing or Store setup.

Windows release checks (after the run): the store job log names the `.msix` it uploaded (or the
notice); with signing on, the cli and app jobs already failed unless `Get-AuthenticodeSignature`
says `Valid` for every signed file; `SHA256SUMS` lists the `.msix` too.

Store versions: Partner Center rejects package versions starting with 0, so a 0.x release has no
`.msix` (the store job ends with a notice). The first Store release is 1.0.0, cut with a
`Release-As: 1.0.0` commit body; see [windows](windows.md#store-versions).

## Throwaway dry run

Do this on a scratch repo or a branch with Actions enabled, never against the real release history.

1. Create a throwaway private repo (e.g. `voidput/starorg-codex-dryrun`), push this tree to its `main`.
   Enable Settings > Actions > "Allow GitHub Actions to create and approve pull requests".
2. Push one `feat:` commit to `main`. The Release workflow opens a "release 0.1.0" PR. To land exactly
   `0.0.1`, add `Release-As: 0.0.1` in a commit body (`git commit --allow-empty -m "chore: release 0.0.1" -m "Release-As: 0.0.1"`).
3. In the release PR diff verify: `Cargo.toml` `[workspace.package] version`, every workspace crate in
   `Cargo.lock` (the 7 listed above), `.release-please-manifest.json`, `CHANGELOG.md` move to `0.0.1` together.
4. Merge it. Verify tag `v0.0.1`, release created, `cli` jobs attached `starorg-codex-v0.0.1-*.tar.gz|zip`
   (each with `starorg-codex`),
   and `SHA256SUMS` is present and matches `sha256sum -c SHA256SUMS` after downloading.
5. Confirm the Tauri bundle filenames carry `0.0.1` (proves `version.workspace = true` resolves).
6. Delete the throwaway repo (or the release and tag) afterwards.

Locally, without GitHub: `npx release-please release-pr --dry-run --repo-url=voidput/starorg-codex --token=$(gh auth token)`
prints the planned diff.

## Prereleases

A version with a SemVer pre-release suffix (`X.Y.Z-beta.1`, `-rc.1`; set it with `"release-as"` in
`release-please-config.json`) is a prerelease. The release job marks its GitHub release as a
prerelease (so `releases/latest` and the in-app updater skip it), builds the Windows installers and
the CLI exe **unsigned** (no Azure Artifact Signing) and skips the Store package. Plain `X.Y.Z`
releases are signed as before.

## Branch protection

Rulesets on GitHub (Settings > Rules): `main` blocks deletion and force pushes and requires signed
commits; `release tags` (`refs/tags/v*`) blocks deleting, moving or force-updating a release tag.
