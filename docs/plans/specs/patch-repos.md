---
title: "Patch repos: patches from git repositories, without an app update"
tags: [docs, plans, specs]
status: draft
updated: 2026-11-29
---

# Patch repos: patches from git repositories, without an app update

Today a text fix reaches people only inside an app release: built-in patches are compiled in
(`BUILTIN` in `crates/starorg-core/src/patch.rs`), and anything else is a file each person
makes or imports by hand (`<data>/patches/*.patch.toml`). This spec adds a third origin:
patches read from git repositories. One official repository carries our fixes between
releases; people can add other repositories, and switch each repository and each patch on or
off.

Nothing here changes the patch format or the patch engine. A patch from a repository is the
same `*.patch.toml`, checked by the same `parse_patch`, with the same guards
(`expect_sha256`, `builds`) and the same outcomes.

## Goals

- A fix or a new name can ship the day it is written, to every build that can read it.
- People can subscribe to other repositories of patches (an org's naming pack, a personal
  set shared with friends).
- One switch per repository and one per patch.
- No new trust in remote content beyond text in `global.ini`: no code, no game data edits.
- Works offline from the last download; the app never depends on the network to apply.

## Not goals

- A patch editor for repositories, or publishing from the app. Contributing is a pull request.
- Private repositories (no tokens are stored for this).
- Hosts other than GitHub in the first version (see Open questions).
- Removing built-in patches. They stay as the floor for a first run without network.

## Words

- **Patch repo**: a public git repository with a `patches/` folder of `*.patch.toml` files
  and a `patch-repo.toml` at its root.
- **Official repo**: `voidput/starorg-codex-patches`, known to the app, listed first.
- **Added repo**: one the person added by address.
- **Pin**: the commit of a repo the app has downloaded and accepted. Apply only ever reads
  the pinned commit from the cache.

## Repository layout

```
patch-repo.toml
patches/
  <id>.patch.toml
```

`patch-repo.toml`:

```toml
schema = 1
name = "StarOrg Codex patches"
description = "Text fixes between app releases."
homepage = "https://github.com/voidput/starorg-codex-patches"

# Optional. Patches listed here start switched off; the person turns them on.
# Everything else starts on. Use it for taste (renames, labels), not for fixes.
opt_in = ["pure-carinite"]
```

Rules for a patch file in a repo, on top of `parse_patch`:

- **Text only.** `[[data]]` entries are refused: the file is skipped with the error "patches
  from a repository may change text only". Game data edits stay built-in.
- **No `fill_name`.** Curated names feed the generators (`curated_names`), so they reach
  further than one line. Built-in only, for now.
- The size limit is the existing `PATCH_LIMIT` (256 KiB) per file. A repo is limited to 500
  patch files and 8 MiB in total; over that, the repo is refused whole.
- A file an older app cannot read (unknown field, `schema` above 1) is skipped with its
  error, as an own patch is today. It never stops the other files or the apply.

## Ids and clashes

A patch from a repo is identified as `<repo-key>/<patch id>`, where the repo key is
`official` or `<owner>-<name>` in lower case. This is the string stored for a switched-off
patch and shown in reports, so two repos may both carry `name-fixes` without clashing.

When two enabled patches set the same key, the order is fixed and the later one wins:
built-in, official repo, added repos in list order, own patches. The loser's entry gets the
outcome `overridden` (new `EntryState`), naming the winner. Own patches last means a person's
own edit always beats a repo.

A built-in patch and an official-repo patch with the same id are one patch: the repo copy
replaces the built-in copy when its `builds` range covers the installed build, so a fix can
be corrected without a release. Added repos never replace a built-in patch.

## Download and integrity

Same model as published dumps (`crates/starorg-core/src/source/dump.rs`): `starorg-core`
links no HTTP client; a transport trait is implemented in `starorg-net` and called only while
the person's switch is on.

1. Resolve the repo's default branch to a commit.
2. Read that commit's tree. Take `patch-repo.toml` and `patches/*.patch.toml` only. Nothing
   else in the repository is downloaded or read.
3. Fetch each file at that commit and check it against the git blob SHA-1 and the size the
   tree lists.
4. Parse every file. Store the set under `<cache>/patch-repos/<repo-key>/<commit>/` with
   SHA-256 sums, written atomically and re-checked on each read.
5. The new commit becomes a **candidate**. What happens next depends on the repo:
   - **Official repo**: the candidate becomes the pin at once.
   - **Added repo**: the candidate waits. The Patches screen says "3 changed, 1 new" and
     shows each changed entry (key, old value, new value). **Accept update** makes it the
     pin. Until then apply keeps using the old pin.

Content is parsed as data only. A repo that fails any check keeps its old pin and shows the
reason.

The check runs when the Patches screen opens and from the post-exit background job, at most
once per 6 hours per repo, and on **Check now**. Unauthenticated GitHub requests only; a rate
limit answer is reported and the old pin stays.

## Trust

What a patch repo can do: put any text the validator accepts into any line of `global.ini`.
It cannot run code, touch files outside the output, or change game data. The existing
validator (`crates/starorg-core/src/validate.rs`) still refuses text that breaks the game's
markup rules.

That is still enough to mislead (a renamed item, a rewritten mission text), so:

- **Official repo**: `main` is protected, a pull request needs a review, commits are signed.
  CI parses every file with the app's own parser and runs every patch against the latest
  LIVE dump; a `missing` or `target-changed` entry fails the build unless the file is marked
  as retired.
- **Added repo**: adding one shows a notice that its author can change the game's text, and
  the address in full. Updates wait for **Accept update** (above). There is no automatic
  acceptance.
- No signature scheme of our own in the first version: integrity rests on TLS to GitHub and
  the blob hashes of a pinned commit, as for dumps. See Open questions.

## Contributing to the official repo

The official repo is set up so a person without git, Rust or the app's source can add a
patch. A first version of all of this exists as a local scaffold (2026-11-29), not yet
published.

- **Issue form** "Propose a patch": kind (fix, or rename/label), key, current text or its
  SHA-256, the change, new text, title, why, source. No long passage of the game's text is
  asked for.
- **Patch from issue** workflow: a maintainer adds the label `accepted`; the workflow writes
  `patches/<id>.patch.toml` from the form (`scripts/issue_to_patch.py`), runs the rules and
  opens a pull request that closes the issue. A form it cannot use gets a comment with the
  reason. The issue text is passed as data and written only as TOML strings. A pull request
  opened by a workflow does not start other workflows, so a maintainer closes and reopens it
  to run the checks.
- **Validate** workflow on every pull request, two jobs:
  - `scripts/validate.py`: the repo rules of this spec (text only, no `fill_name`, limits,
    file name is the id, `opt_in` names real patches) plus two the repo adds: every entry
    carries `expect_sha256`, and one patch per key across the repo.
  - `scripts/check_with_app.sh`: downloads the latest released `starorg-codex` command-line
    tool, checks its attestation, and parses every patch with it (`patches --json` against
    an empty temporary data folder; no game install needed).
- **Scripts for people**: `scripts/new_patch.py` writes a patch from a key, the current
  text and the new text, and computes the guard, so the game's text never enters the repo.
- **Agent rules and skills**: `CLAUDE.md` (never invent a key, a text or a hash; text only;
  say what was not checked) and two Claude Code skills, `add-patch` and `review-patch`.
- **Docs**: `README.md`, `CONTRIBUTING.md` (format, rules with reasons, review steps,
  retiring a patch), a pull request template.

Still to add once the repo is public: branch rules on `main` (review required, signed
commits, the two Validate jobs required), the repo setting that lets Actions open pull
requests, the labels `patch` and `accepted`, and the check against the latest LIVE dump
named under Trust (the scaffold checks format and rules only, not that a key exists or
that a guard matches the game).

## Settings and storage

`config.toml`:

```toml
[patch_repos]
enabled = true            # the master switch (Settings -> Network)

[[patch_repos.repo]]
url = "https://github.com/voidput/starorg-codex-patches"
enabled = true

[[patch_repos.repo]]
url = "https://github.com/someorg/their-patches"
enabled = false
```

- The official repo is always in the list; it can be switched off but not removed.
- A switched-off repo is not checked and its patches are not applied; its cache stays.
- **Remove** deletes the entry and its cache.
- Per-patch switches stay where they are today, in the profile's `disabled_patches`, with
  the `<repo-key>/<id>` form for repo patches. An `opt_in` patch is the reverse: it is off
  until its id is in a new profile list `enabled_patches`.
- Pins and candidates: `<data>/patch-repos.json` (`repo-key -> {pin, candidate, checked_at,
  error}`), written atomically under a lock.

**Default of the master switch: on**, for the official repo only, matching "prebuilt game
data" (the one request the app makes by default today). The setup wizard's Preferences step
names it. The Microsoft Store build follows the same rule (it fetches data, not updates).
This default is a decision for the owner; see Open questions.

## Screens

- **Patches**: the list groups by origin: Built-in, each repo by name, Own. A repo header has
  its switch, the pinned commit's date, **Check now**, and for an added repo with a waiting
  candidate, **Review update**. Each patch keeps its switch and state badge.
- **Patches -> Repositories -> Add**: an address field, the notice, then the repo's name,
  description and patch count before **Add**. A new added repo starts with its patches off
  as a set until the person switches the repo on.
- **Settings -> Network**: "Download patches from patch repositories", with the list of
  repositories it covers.
- An own patch can still be exported and imported as today. **Copy to own patches** on a repo
  patch makes an own copy the person can edit; the repo patch is then switched off.

## Command line

- `starorg-codex patches --channel LIVE` lists repo patches with their origin.
- `starorg-codex patches repos` lists repos, pins and waiting candidates.
- `starorg-codex patches repos add <url>`, `remove <url>`, `enable <url>`, `disable <url>`,
  `accept <url>`.
- The CLI never connects (it links no HTTP client). It reads the cache the app filled; `add`
  records the entry and the app fetches it.

## Privacy

One more row in `docs/privacy.md` -> Network: what is requested (the commit, the tree, the
patch files), from where (`api.github.com`, `raw.githubusercontent.com`, per repo), that no
token and nothing about the person or their game is sent, and that an added repo's host sees
the request like any web request.

## Code map

| Part | Where |
|---|---|
| Repo file format, repo rules, ids, clash order, `overridden` | `crates/starorg-core/src/patch.rs` |
| `PatchOrigin::Repo { key, commit }`, loading from the cache | `crates/starorg-core/src/patch.rs` (`load_patches`) |
| Transport trait, pin and candidate store, cache layout | new `crates/starorg-core/src/source/patch_repo.rs` |
| HTTP transport | `crates/starorg-net` (beside the dump transport) |
| Config and profile fields | `crates/starorg-core/src/config.rs`, `enhance/profile.rs` |
| Contract types, commands, both mocks | `app/src-tauri/src/contract` |
| Screens | `app/src/components/screens/PatchesScreen.svelte`, Settings -> Network |
| CLI | `crates/starorg-cli/src/apply_cmds.rs` |
| Official repo and its CI | new repository `voidput/starorg-codex-patches` |

## Tests

- Parser: a repo file with `[[data]]` or `fill_name` is refused; size and count limits.
- Order: built-in, official, added, own; `overridden` names the winner.
- Official repo copy replaces the built-in copy of the same id only inside its `builds` range.
- Integrity: wrong blob hash, wrong size, changed cache file: old pin kept, reason shown.
- Added repo: a candidate is not applied before accept; the shown changes match the files.
- Switch off (master, repo, patch): no request, no apply; cache kept.
- Old app reading a newer file: that file skipped, the rest applied.
- A mock transport for all of the above; one ignored test against the real official repo.

## Rollout

1. Core: repo rules, origin, clash order, cache and pins, mock transport. No network yet.
2. Network transport and the master switch; official repo only; Patches screen grouping.
3. Added repos: add, review, accept, remove; CLI `patches repos`.
4. Official repo with CI and the contribution path (see Contributing to the official repo);
   first content is the text-only built-in patches (`name-fixes`, `quest-items`) and the
   opt-in `pure-carinite`. Built-in patches with `[[data]]` or `fill_name` stay in the app.
5. Docs: user guide (Patches), privacy, this spec to `status: done`.

## Open questions

1. **Default of the master switch**: on (fixes reach people without a step) or off (no new
   request without a choice)? The draft says on, official repo only.
2. **Signing**: is TLS to GitHub plus pinned blob hashes enough for the official repo, or
   should its index be signed with a key the app carries (as the updater does)?
3. **Hosts**: GitHub only, or any git host over HTTPS? Other hosts need either a git client
   in the app or a per-host API.
4. **`fill_name` from the official repo**: wanted for missing item names between releases,
   but it feeds generators. Allow for the official repo only?
5. **Taste packs**: one official repo with `opt_in`, or a second official repo for renames
   and labels so fixes and taste never mix?
