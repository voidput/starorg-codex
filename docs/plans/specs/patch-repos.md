---
title: "Patch repos: patches from git repositories, without an app update"
tags: [docs, plans, specs]
status: done
updated: 2026-12-27
---

# Patch repos: patches from git repositories, without an app update

Today a text fix reaches people only inside an app release: built-in patches are compiled in
(`BUILTIN` in `crates/starorg-core/src/patch.rs`), and anything else is a file each person
makes or imports by hand (`<data>/patches/*.patch.toml`). This spec adds a third origin:
patches read from git repositories. One official repository carries our fixes between
releases; people can add other repositories, and switch each repository and each patch on or
off.

A patch from a repository is the same `*.patch.toml`, checked by the same `parse_patch`, with
the same guards (`expect_sha256`, `builds`). Two things do change, and both are named here:

- **The patch format gets one optional field**, `revision` (see Ids and clashes).
- **The engine gets an order between patches** and one new outcome, `overridden` (see Engine
  changes). The ADR `docs/decisions/own-patch-format.md` is updated with it.

## Goals

- A fix or a new name can ship the day it is written, to every build that can read it, on
  every computer where the app runs. The command-line tool and the launch hooks never
  connect, so a computer that only uses those gets a repo update after the app has next run.
- People can subscribe to other repositories of patches (an org's naming pack, a personal
  set shared with friends).
- One switch per repository and one per patch.
- No new trust in remote content beyond text in `global.ini`: no code, no game data edits.
- Works offline from the last download; the app never depends on the network to apply.
  Accepted content is kept in the data folder, not the cache, so clearing the cache does not
  remove it.

## Not goals

- A patch editor for repositories, or publishing from the app. Contributing is a pull request.
- Private repositories (no tokens are stored for this). Lifted in 2.3 by
  [private patch repos](private-patch-repos.md), which changes nothing else here.
- Hosts other than GitHub (see Decisions).
- Removing built-in patches. They stay as the floor for a first run without network.

## Words

- **Patch repo**: a public git repository with a `patches/` folder of `*.patch.toml` files
  and a `patch-repo.toml` at its root.
- **Official repo**: `voidput/starorg-codex-patches`, compiled into the app, listed first.
- **Added repo**: one the person added by address.
- **Repo key**: the string that names a repo everywhere: `official`, or `<owner>/<name>` in
  lower case for an added repo.
- **Pin**: the commit of a repo the app has downloaded and accepted, with a digest of its
  files. Apply only ever reads the pinned commit from the store.
- **Candidate**: a downloaded and checked commit that is not the pin yet.
- **Store**: `<data>/patch-repos/`, where pinned and candidate file sets are kept.

**As built (2026-11-29).** Rollout steps 1 to 3 and the docs of step 5 are built on
`feat/patch-repos`. Where the build differs from the first text of this spec, the sections
below describe what was built and say so with "As built".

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

# Optional. Patches listed here start switched off; the person turns them on.
# Everything else starts on. Use it for taste (renames, labels), not for fixes.
opt_in = ["pure-carinite"]
```

Rules for `patch-repo.toml`. Every field is text the repo's author chose, so it is treated
as untrusted:

- At most 64 KiB, UTF-8. A repo without a readable `patch-repo.toml` is refused whole.
- `schema` must be 1. A higher number refuses the repo with "needs a newer app". Unknown
  fields are ignored, so a later field does not lock older apps out.
- `name`: at most 80 characters; `description`: at most 300. Plain text, no control
  characters. A field that breaks this refuses the repo.
- `opt_in`: at most 500 ids. An id that names no patch in the repo is ignored.
- There is no `homepage` field. The app shows the address the person typed and opens no
  link from a repo (`docs/privacy.md`: the app opens only four fixed addresses).
- The app's heading for an added repo is always `<owner>/<name>` from the address. The
  declared `name` is shown below it as "calls itself ...". The official repo's heading is
  fixed in the app and its declared name is never shown.

Rules for a patch file in a repo, on top of `parse_patch`:

- **Text only.** `[[data]]` entries are refused: the file is skipped with the error "patches
  from a repository may change text only". Game data edits stay built-in.
- **No `fill_name`.** Curated names feed the generators (`curated_names`), so they reach
  further than one line. Built-in only, for now.
- **Loc entry ids are unique and not numbers.** An entry is named `loc:<id or index>` in
  outcomes and the review, so a repeated id, or an id like `3` beside an unnamed entry at
  place 3, would fold two entries into one there. Such a file is skipped with its error.
- The size limit is the existing `PATCH_LIMIT` (256 KiB) per file. A repo is limited to 500
  patch files and 8 MiB in total (`patch-repo.toml` counts toward the 8 MiB).
- As built: a repo without a `patches/` folder is accepted with no patches (its check then
  makes one folder listing, not two). A `patches` entry that is not a folder refuses it.

What a failure does:

| Failure | Result |
|---|---|
| Blob hash or size wrong; a file over `PATCH_LIMIT`; more than 500 files or 8 MiB; a path rule broken (see Download and integrity); `patch-repo.toml` missing, unreadable or breaking a rule above | The repo is refused whole: no candidate, the old pin stays, the reason is shown |
| One patch file fails `parse_patch` (unknown field, `schema` above 1) or breaks a repo rule (`[[data]]`, `fill_name`) | That file is skipped with its error, as an own patch is today. It is still stored and it is listed with its error under the repo. The other files apply |

So an older app pins a commit that holds one file it cannot read, and uses the rest.
`parse_patch` and the repo rules run on every load from the store, not only at download: a
store written by another app version, or edited on disk, gets the same checks.

## Ids and clashes

**Repo key.** `official`, or `<owner>/<name>` lower-cased. The key keeps the `/`, so
`a-b/c` and `a/b-c` are two keys. An added repo's key always holds one `/` and `official`
holds none, so they cannot meet.

**Address.** Only `https://github.com/<owner>/<name>` is accepted, with an optional trailing
`/` or `.git`. `<owner>` is 1 to 39 characters of letters, digits and `-`; `<name>` is 1 to
100 characters of letters, digits, `-`, `_` and `.`, and not `.` or `..`. As built, the
`https://github.com/` part is matched without regard to case, and a name that still ends in
`.git` after the one `.git` is taken off is refused (GitHub allows no such name, and
`x.git.git` would be stored as `x.git` and read back as `x`). The stored form is
lower case, without `.git` and without the trailing slash. The address is checked in
`starorg-core` every time `config.toml` is read: an entry that fails is ignored, shown with
its error, and never requested. As built, the same holds for an entry that is the official
address, repeats an earlier key, or comes after the 20th. Adding is refused for an address
whose key is already in the list, for the official address ("already there as the official
repository"), and above 20 added repos.

**Patch id.** Every loaded patch has one qualified id, `LoadedPatch.qid`:

| Origin | `qid` |
|---|---|
| Built-in | `<id>` |
| Own | `<id>` |
| Official repo | `official/<id>` |
| Added repo | `<owner>/<name>/<id>` |
| Official copy that replaces a built-in (below) | `<id>`, the built-in's |

Everything that used `file.id` to name a patch uses `qid`: the profile's switch lists,
`EntryOutcome.patch`, `LocEdit.patch`, `PatchOutcome.id`, `summarise`, the patch-set hash,
and in the contract `PatchView.id`, `PatchRef.id`, `set_patch_enabled`, `patch_detail`.
`file.id` stays the id inside the file.

Duplicates: an own patch with the id of a built-in or of another own patch is the error
"duplicate patch id", as today. Inside one repo two files cannot share an id (the file name
is the id, and names that differ only in case refuse the repo). The same id in two origins
is allowed: the qids differ.

**Patch-set hash.** A built-in or own patch contributes `qid:sha256:enabled` as today, so
the hash of a set without repos does not change on upgrade. A repo patch contributes
`qid:sha256:enabled:<repo key>:<commit>:<rank>`, where rank is its place in the order below.
So a new pin, a reordered repo list, or a copy that starts or stops replacing a built-in
changes the hash, and status says the channel needs a re-apply.

**`load_patches`.** New signature: `load_patches(dirs, switches, build)`, where `switches`
holds the profile's `disabled` and `enabled` lists and `build` is the channel's build when
there is one. It reads `config.toml` `[patch_repos]`, `patch-repos.json` and the store by
itself. A caller that passed `&[]` passes empty switches and no build: it gets every patch
with its default switch, repo patches of switched-on repos included, and no official copy
replaces a built-in (that needs a build).

**Official copy of a built-in.** An official-repo patch with the id of a built-in patch is
the same patch in a newer copy, so a fix can be corrected without a release. The pair is one
row and has one switch.

- New optional patch field `revision = <n>` (whole number, 0 when absent). This is a change
  to the patch format: every app version with this feature reads it in built-in, own and
  repo files. It means something only for this rule.
- The official copy is used in place of the built-in when all of these hold: the official
  repo is switched on; the copy was read and passes the repo rules; the installed build is
  known and inside the copy's `builds` range (an unknown build never counts as inside); and
  the copy's `revision` is higher than the built-in's. Otherwise the built-in applies. So an
  old pin never replaces a newer built-in that a later app release ships.
- The row keeps the built-in's `qid` (`<id>`). It is off when `disabled` holds `<id>` or
  `official/<id>`, so a person who switched the built-in off keeps it off, and "Fix known
  text bugs" off (which lists built-in ids) covers it. `opt_in` is ignored for it.
- The list shows one row. As built, a used copy is listed under the official repo's heading
  with a "Replaces built-in" badge (the command line prints "(official, replaces built-in)");
  otherwise the row is the built-in's, under Built-in. A copy that is not used is not listed.
- The official repo or the copy failing in any way brings the built-in back.
- A built-in with `[[data]]` or `fill_name` entries is never replaced (a repo file can hold
  neither, so its edits would vanish): the built-in applies and the copy is listed as
  skipped with its error.
- `builtin_item_names` (the blueprint catalog's names) keeps reading `BUILTIN` only: the
  catalog names blueprints the same for everyone. A fix to an item name that owned
  blueprints are matched by therefore also ships in the next app release; the official
  repo's CONTRIBUTING file says so.
- Added repos never replace a built-in patch. "Fix known text bugs" off does not cover
  official patches that have no built-in twin; the official repo's own switch does.

## Engine changes

Today every loc entry on a key that two enabled, in-range patches write gets `conflict` and
nothing is written. That stays true inside one tier. Between tiers there is now an order.

**Order (rank), lowest first:** built-in, official repo, added repos in list order, own
patches. An official copy that replaces a built-in has the official rank.

**Who competes.** Loc entries of patches that are enabled and in range, grouped by folded
key. Every op counts (`set`, `append`, `prepend`, `replace`, `append_from`, and `fill_name`
entries). A disabled or out-of-range patch never competes. Data entries are not part of
this (repo patches have none).

**Rule, per key with more than one writer.** Each entry is first evaluated alone, as today.
Then, from the highest rank down:

1. A rank with two or more writers of the key (two entries in one file, two files of one
   repo, two own patches, two built-ins): each gets `conflict`, as today, and the rank does
   not take the key.
2. A rank with one writer takes the key when its own state is `applies` or `not-needed`.
   Every writer in a lower rank then gets `overridden`, with the taker's qid in the detail,
   and writes nothing.
3. A writer whose own state is anything else (`target-changed`, `missing`,
   `nothing-to-add`, `no-data`) keeps that state and the key passes to the next rank down.

So a person's own edit always beats a repo, and a later patch whose guard no longer matches
does not block an earlier fix that still does. `not-needed` takes the key because the game's
text is already what that patch wants. When the taker's value is later dropped by the
validator, the key stays unpatched with the usual warning.

- `overridden` is a new `EntryState`. It does not warn (`EntryState::warns`).
- `curated_names` uses the static part of the rule: a `fill_name` value is offered to the
  generators only when its entry is the single writer in the highest rank that writes the
  key. It never offers a name the engine could drop.
- "No ordering" in the ADR still holds for what entries read (one snapshot); the ADR's
  state list gains `overridden` and a paragraph on the order.
- Contract: `PatchState` gains `Overridden`, with the TypeScript type and the test that
  every `EntryState` is a `PatchState` (`app/src-tauri/src/contract/tests.rs`).

## Download and integrity

Same model as published dumps (`crates/starorg-core/src/source/dump.rs`): `starorg-core`
links no HTTP client; a transport trait is implemented in `starorg-net` and called only while
the person's switch is on. It is a new trait, `PatchRepoTransport`, not `DumpTransport`
(that one is tag-shaped and reads whole trees).

Requests, per repo and check:

1. `GET api.github.com/repos/{owner}/{name}`: the repo's numeric `id` and `full_name`.
2. `GET .../repos/{owner}/{name}/commits/HEAD`: the commit of the default branch and its
   date. No name the remote gave is ever put into a URL.
   When the commit is the pin or the candidate, the check ends here (2 requests).
3. `GET .../git/trees/{commit}`, not recursive: the root. Only the entries `patch-repo.toml`
   and `patches` are looked at.
4. `GET .../git/trees/{sha of patches}`, not recursive.
5. `raw.githubusercontent.com/{owner}/{name}/{commit}/{path}` for each file taken.

Rules:

- **Redirects are not followed.** A 301, 302, 307 or 308 is the error "repository moved";
  the old pin stays. (GitHub answers a renamed repo with a redirect, and the old name can
  be taken by someone else.)
- **Repo identity.** An added repo's numeric id is stored when it is added. A later check
  whose `id` or lower-cased `full_name` differs is refused ("this is not the repository you
  added"), the pin stays, and the way on is Remove and add again. The official repo's id is
  compiled in.
- **Paths.** A tree entry is taken only when it is exactly `patch-repo.toml` in the root, or
  `<stem>.patch.toml` directly in `patches/`, where `<stem>` follows the patch id rule
  (letters, digits, `-`, `_`) and is at most 64 characters. The entry must be a regular
  file (mode `100644` or `100755`). An entry with one of these names and another mode (a
  symlink, a folder, a submodule) refuses the repo. Names in `patches/` that differ only in
  case, or a stem that is a Windows device name (`con`, `prn`, `aux`, `nul`, `com1`-`com9`,
  `lpt1`-`lpt9`), refuse the repo. Everything else in the repository, folders under
  `patches/` included, is never requested.
- **Limits before download.** The file count, each file's size (`PATCH_LIMIT`; 64 KiB for
  `patch-repo.toml`) and the 8 MiB total are checked on the tree listing, before the first
  file is requested. A truncated listing refuses the repo. Each file is then read with the
  listed size as its maximum and must have exactly that size and the listed git blob SHA-1.
- **Store.** The set is written to `<data>/patch-repos/<folder>/<commit>/`, flat, under the
  checked names, with a `meta.json`, atomically (temp folder, fsync, rename). `<folder>` is
  `official`, or `r-` plus the first 32 hex digits (128 bits) of the SHA-256 of the repo
  key, so no text from an address becomes a path and two keys cannot be made to share a
  folder. `meta.json` records the repo key, the numeric repo
  id, the commit, its date and each file's size, git SHA-1 and SHA-256.
- **On every read** the app checks that `meta.json` names this repo key and this commit,
  that each file matches its SHA-256, and that the digest of the file set (SHA-256 over the
  sorted `name:sha256` lines) is the one stored in the pin. Then it parses (above).
- **Missing or changed pinned files** (deleted by hand, a failed disk): the repo's patches
  are not loaded and one error says "repository content is missing or was changed on disk";
  built-in copies apply. At the next check the app fetches exactly the pinned commit again
  and takes it only when its digest equals the pin's; this needs no new review. A check
  reads every stored file of the pin and the candidate to find this, not only `meta.json`;
  a damaged candidate is downloaded again (or dropped when the repo no longer offers it).
  The set moves into the store under the lock, with the record.
- **Pruning.** After a pin changes, every commit folder of that repo other than the pin and
  the candidate is deleted. Temp folders of a crashed download older than an hour are
  removed, as the dump cache does. As built, the folders are pruned after every check that
  worked, and an accept keeps only the new pin.

What happens to a downloaded set:

- **Official repo**: the candidate becomes the pin at once. This is switched on only by
  setting the compiled-in repo id, which is done when the checklist under Trust is complete
  (Rollout step 4). Until then the app does not request the official repo at all and shows
  it as "not published yet".
- **Added repo**: the candidate waits for a review (below). Until **Accept update**, apply
  keeps using the old pin. There is no automatic acceptance.

**The review** compares the candidate with the pin (or with nothing, at a first add) and
hides nothing:

- a count line, "3 changed, 1 new, 1 removed";
- new patches with every entry (key, op, text, guard yes or no, build range);
- removed patches;
- changed patches, with every field that differs, per entry: `op`, `value`, `find`, `from`,
  `from_part`, `separator`, `requires`, `optional`, `expect_sha256` (added, changed or
  dropped), and the patch's `title`, `builds` and `revision`; as built also the entry's `key`
  and the patch's `description` and `reference`. The review compares the parsed files, so a
  change to comments only is not listed;
- patches whose default changed ("now on by default", "now off by default");
- files that could not be read, with their error.

**Accept** names the commit the person was shown. When the candidate is no longer that
commit, nothing is accepted and the review is shown again.

**Only reviewed files apply.** As built, accept records with the pin the patch files the review
showed (name and SHA-256) and the app version. A file that could not be read then, such as one
whose `min_app` is newer than the app, is not accepted with it: after an upgrade it reads but
stays off, listed as "not reviewed yet". The pin's own commit then waits as the candidate (raised
at app start, after a check and by `patches repos` / `repos accept`), and its review compares it
with the pin as it applies, so the file shows as new with every entry. Cancel keeps it off and it
is raised again. A pin accepted before this was recorded holds every file an app before 1.9.0
could not read (schema 2, which `min_app` needs), so it is reviewed once more. A held file is
listed with the repo's skipped files and not in its patch count. The official repo is pinned
without a review, so nothing of it is held.

A patch that leaves `opt_in` in the official repo turns on for people who never chose: that
is the same power as adding a new patch there, and it is written to Activity. As built,
Activity also gets each new official pin with its count line, a waiting update, a restored
pin, each failed check, and every switch, add, accept and remove of a repo.

**When checks run.** At app start (once, in the background), when the Patches screen opens,
and on **Check now**. Not from the post-exit job: that is the command-line tool, which
never connects. As built, the start check does not run on a first run (the setup wizard
names the switch there), and switching a repo on, **Fetch** in the Add dialog and **Review**
of a repo with no pin each check that one repo at once.

- At most once per 6 hours per repo for the two automatic triggers. A failed check also
  sets the time and is tried again after 30 minutes. The functions take the time as a
  parameter, so tests use their own clock.
- An automatic trigger checks the official repo and at most 5 added repos, longest
  unchecked first.
- **Check now** ignores both waits. As built, Check now on one repo checks that repo only and
  is refused for a switched-off added repo; without a repo it checks every switched-on repo,
  without the cap of 5.
- GitHub allows 60 unauthenticated API requests per hour per IP address, shared with the
  prebuilt-data check and the update check. A check costs 2 API requests when nothing
  changed and 4 when something did. A 403 or 429 with `x-ratelimit-remaining: 0` is its own
  error with the reset time ("GitHub's request limit is used up until 14:32"); no repo is
  requested before that time, **Check now** included. The reset is kept apart from the
  repo's own retry time (30 minutes); without a reset header it is 15 minutes from the
  answer, and a reset more than 2 hours ahead is taken as 2 hours.
- Each request times out after 20 seconds (connecting: 10) and a whole repo check after 60;
  a check stops between requests when a switch goes off. A stopped or failed check leaves no
  candidate. As built, the 60 seconds are the app's budget (`CHECK_BUDGET`), checked between
  requests. API answers are read up to 4 MiB (the repository record up to 1 MiB).
- A repo that is switched on and has no pin is checked as soon as it is switched on. As
  built, that is the official repo only: an added repo with no pin cannot be switched on (app
  and command line); its way on is Review, which downloads it. Switching any repo on checks
  it at once.

Unauthenticated requests only. Content is parsed as data only.

## Trust

What a patch repo can do: put any text the validator accepts into any line of `global.ini`.
It cannot run code, touch files outside the output, or change game data. The existing
validator (`crates/starorg-core/src/validate.rs`) still refuses text that breaks the game's
markup rules.

That is still enough to mislead (a renamed item, a rewritten mission text), so:

- **Official repo**: updates are pinned without a review, so the app requests it only once
  this checklist is done. Owner: the app's owner. None of it can be checked by this
  repository's tests.
  - [x] `main` is protected: a pull request and a review are required.
  - [x] Signed commits are required on `main`.
  - [x] Both Validate jobs are required checks.
  - [ ] CI runs every patch against the latest LIVE dump; a `missing` or `target-changed`
        entry fails the build unless the file is marked as retired. Not built: it needs a
        public source of the stock text's hashes per build; tracked in
        [#67](https://github.com/voidput/starorg-codex/issues/67).
  - [x] The repo's numeric id is compiled into the app (`OFFICIAL_REPO_ID`, 1476949640; set
        2026-11-29 by the owner's call, before the LIVE dump check in CI exists).
- **Added repo**: adding one shows a notice that its author can change the game's text, and
  the address in full. The first content and every update wait for a review and **Add** or
  **Accept update**.
- No signature scheme of our own in the first version: integrity rests on TLS to GitHub, the
  repo's numeric id, and the blob hashes of a pinned commit, as for dumps (see Decisions).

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
    tool, checks its attestation, and runs `starorg-codex patches check <dir>` (see Command
    line). It needs the first release that has that command; until then `validate.py` is
    the only gate.
- **Scripts for people**: `scripts/new_patch.py` writes a patch from a key, the current
  text and the new text, and computes the guard, so the game's text never enters the repo.
- **Agent rules and skills**: `CLAUDE.md` (never invent a key, a text or a hash; text only;
  say what was not checked) and two Claude Code skills, `add-patch` and `review-patch`.
- **Docs**: `README.md`, `CONTRIBUTING.md` (format, rules with reasons, review steps,
  retiring a patch, `revision` for a copy of a built-in, and that an item-name fix also
  goes into the app), a pull request template.

Still to add once the repo is public: the checklist under Trust, the repo setting that lets
Actions open pull requests, and the labels `patch` and `accepted`. The scaffold checks format
and rules only, not that a key exists or that a guard matches the game.

## Settings and storage

`config.toml`:

```toml
[patch_repos]
download = false          # the master switch; written only when off (on = no key)
official = false          # the official repo's switch; written only when off

[[patch_repos.repo]]      # added repos only, in list order
url = "https://github.com/someorg/their-patches"
enabled = false
```

- **Master switch** ("Download patches from patch repositories"): off means no request for
  any repo. It is a network switch only: pinned content keeps applying with it off, as
  cached dumps stay readable. On by default; on a fresh install the only repo is the
  official one, so that is the only request the default makes (Decision 1). An added repo
  is requested only after the person adds it.
- **The official repo is not in the list.** Its address and id are compiled in; it has only
  its switch. It cannot be removed.
- **Repo switch**: a switched-off repo is not checked and its patches are not applied; its
  store folder stays. A new added repo starts switched off.
- **Remove** deletes the entry, its record in `patch-repos.json`, its store folder, and its
  ids (`<owner>/<name>/...`) from the `[patches]` lists of every channel profile under
  `<data>/channels/`.
- **Per-patch switches** are per channel, in `profile.toml`:

  ```toml
  [patches]
  disabled = ["name-fixes", "someorg/their-patches/renames"]
  enabled = ["official/pure-carinite"]
  ```

  `disabled` is the list of today. `enabled` is new, for `opt_in` patches; in the contract
  it is `Profile.patches_enabled` beside `patches_disabled`. No profile schema bump: an
  older app ignores the key and keeps it when it saves. A patch is off when its qid is in
  `disabled`; else on when it is in `enabled`; else it has its default, which is off when
  the pinned `patch-repo.toml` lists it in `opt_in` and on otherwise. `disabled` wins over
  `enabled`. An update never edits these lists; an id that matches no patch does nothing.
  Presets carry no patch switches.
- **Pins and candidates**: `<data>/patch-repos.json`:

  ```json
  { "schema": 1, "repos": { "someorg/their-patches": {
      "repo_id": 123456,
      "pin":       { "commit": "<40 hex>", "digest": "<sha256>", "date": "2026-11-20T10:00:00Z" },
      "candidate": { "commit": "<40 hex>", "digest": "<sha256>", "date": "2026-11-28T09:00:00Z" },
      "checked_at": 1796000000, "retry_at": 0, "rate_reset": 0, "error": "" } } }
  ```

  As built, `rate_reset` holds GitHub's reset after a rate-limit answer (0 otherwise), apart
  from `retry_at`.

  Written atomically. One lock, `<data>/locks/patch-repos.lock`, is held for every change
  to this file, to the store, and to `[patch_repos]` in `config.toml` (read, change, write
  under the lock), by the app and by the command-line tool alike. A record with no config
  entry and no pin (a preview the person never finished) is deleted at app start. As built,
  store folders no record names are deleted then too. `Config::save` keeps the
  `[patch_repos]` table that is on disk, so only the lock-holding update writes it.

**Default of the master switch: on**, matching "prebuilt game data" (until now the one
request the app makes by default). The setup wizard's Preferences step names it. The
Microsoft Store build follows the same rule (it fetches data, not updates). A person who
updates from a version without the feature sees a one-time notice before the first check
("Text fixes may now be downloaded from GitHub", with a way to the switch), as prebuilt
game data has. The owner chose this default (see Decisions).

## Screens

- **Patches**: the list groups by origin: Built-in, Official (as built, headed "Official
  StarOrg Codex patches"), each added repo under `<owner>/<name>`, Own. A repo header has its switch, the pinned commit's date, **Check
  now**, its last error, the files it skipped, and for an added repo with a waiting
  candidate, **Review update**. Each patch keeps its switch and state badge.
- **Patches -> Repositories -> Add**, in this order:
  1. An address field. A bad address is refused here.
  2. The notice, with the address in full, and **Fetch**. Pressing Fetch is what allows the
     request; with the master switch off it says to turn that on first.
  3. The review of what was fetched: declared name and description, and every entry of
     every patch, as a first review (Download and integrity).
  4. **Add** accepts that commit as the first pin and writes the entry, switched off.
     **Cancel** deletes what was fetched.
  Switching the repo on applies its pin. A repo the command-line tool added has no pin: it
  shows "not reviewed yet" with **Review**, which runs steps 2 to 4.
- **Settings -> Network**: "Download patches from patch repositories", on by default, with
  the list of repositories it covers (the official one and every added one). The card's
  text changes to: `Off by default, except "Download patches from patch repositories". With
  these and Game data -> "Download prebuilt game data" off, StarOrg Codex' own code makes no
  network request.`
- An own patch can still be exported and imported as today. **Copy to own patches** on a repo
  patch writes an own patch from the parsed file (comments are not kept): id `user-<id>`,
  or `user-<id>-2`, `-3`, ... when that is taken; the file name follows the id; the title
  gets " (copy)". The repo patch is then switched off in the current channel only. In
  other channels both are on and the own copy wins by the order. As built, the copy's
  `revision` is reset to 0, and an id is taken when a loaded patch or an own file has it.

## Command line

- `starorg-codex patches --channel LIVE` lists repo patches with their origin and qid.
- `starorg-codex patches repos` lists repos, pins, waiting candidates, errors and skipped
  files.
- `starorg-codex patches repos add <url>` prints the notice and records the entry, switched
  off, with no pin. The app shows the review before it can ever apply.
- `... repos remove <url>`: as Remove. For the official address it is an error.
- `... repos enable <url>`, `disable <url>`: the repo switch (the official address works
  here). `enable` on a repo with no pin is an error that says to review it in the app.
- `... repos accept <url>` prints the same review as the app and changes nothing;
  `--yes` accepts the candidate it printed. As built, `--yes` needs `--commit <sha>` (the full
  id or its first 7 or more hex digits, as the review prints it); when another candidate is
  waiting, nothing is accepted. As built, `accept` of the official address is an
  error (its updates need no review).
- `starorg-codex patches check <dir> [--json]`: parses `<dir>/patch-repo.toml` and
  `<dir>/patches/*.patch.toml` with the repo rules and limits of this spec. It reads no
  data folder, and exits non-zero on any error. The official repo's CI uses it. As built,
  `--json` is the global flag, exit is 1 on any error, and an `opt_in` id that names no
  patch is a note, not an error.
- `starorg-codex patches check <dir> --strings <file> [--json]` (2.2, issue #67, the app
  half): also runs every patch that passed the rules against the game's text, through the
  same engine call that gives `patches` its outcomes (`merge` with no generators and no game
  data; code in `crates/starorg-cli/src/patch_text_check.rs`). `<file>` is the game's
  `global.ini` or the app's `game-strings-english.json` (its `strings` object); a redacted
  dataset (a published dump, which leaves out most text) is refused, and a file of neither
  format is an error that says so. Every patch is on with its options at their defaults; no
  build is known, so `builds` ranges are not enforced. Each entry gets the app's state:
  `applies`, `not-needed`, `missing` (the key is not in the text), `target-changed` (the
  text no longer matches `expect_sha256`, or a `replace` find text is not there exactly
  once), `conflict` (two patches write one key), `nothing-to-add`, `disabled` (an option
  off by default). Exit 1 when any entry is `missing`, `target-changed` or `conflict` (the
  states that make an apply "applied with warnings"); no flag turns that off. Output prints
  the key and the engine's detail only, never the game's text. JSON (schema 1) adds to the
  fields above: `strings` (`format`: `global.ini` or `game-strings-json`, `keys`), `entries`
  (each `patch`, `entry` as `loc:<id or index>`, `key`, `state`, `ok`, and `detail` when
  there is one) and `failing` (the count of entries that are not `ok`); `ok` is false when
  any entry fails.
- **CI in the patches repository (not wired yet).** The CI needs the current LIVE text, and
  there is no public per-build source of it: sc-gamedata publishes name keys only (the
  redacted dump), and the game's own file is CIG's text, which the repository must not
  hold. Once a text source exists, the maintainer adds one step to the `app` job of
  `validate.yml`, after "Parse every patch with the app's own parser":

  ```yaml
      - name: Check every patch against the LIVE text
        run: |
          # STRINGS_URL: the per-build source of the LIVE global.ini (to be decided).
          curl -fsSL "$STRINGS_URL" -o "$RUNNER_TEMP/global.ini"
          "$CLI" patches check . --strings "$RUNNER_TEMP/global.ini"
  ```

  The file stays in the runner's temp folder and is never committed; the step's log shows
  keys and states only.
- The CLI never connects (it links no HTTP client). It reads the store the app filled.

## Privacy

Edits to `docs/privacy.md` -> Network:

- The lead paragraph: with the default settings the app's own code makes **two** kinds of
  request, prebuilt game data and patch repositories; turn both off and it makes none.
  "Each other item below is off until you turn it on."
- One more row, "Download patches from patch repositories (Settings -> Network, **on** by
  default)": what is requested (the repository's public record, its newest commit, two
  folder listings, the patch files), from where (`api.github.com`,
  `raw.githubusercontent.com`), when (app start, opening Patches, Check now, Fetch in the
  Add dialog; at most every 6 hours per repo unless asked), that the request names only the
  repository, that no token and nothing about the person or their game is sent, that the
  official repository is the only one asked until the person adds another, how it is stored
  (`[patch_repos] download = false`), and that with it off the patches already downloaded
  keep applying. The host is always GitHub, also for an added repo.
- "The command-line tool and the MCP server never make these requests" holds for this row
  too.
- The `starorg-net` crate doc names the new requests.

## Code map

| Part | Where |
|---|---|
| `revision`, repo rules, `qid`, rank, clash rule, `overridden`, official copy | `crates/starorg-core/src/patch.rs` |
| `PatchOrigin::Repo { key, commit }`, loading from the store | `crates/starorg-core/src/patch.rs` (`load_patches`) |
| Address check, transport trait, pin and candidate records, store layout, review diff, mock transport | new `crates/starorg-core/src/source/patch_repo.rs` |
| HTTP transport | new `crates/starorg-net/src/patch_repos.rs` |
| `[patch_repos]` | `crates/starorg-core/src/config.rs` |
| Remove's switch clean-up (`drop_patch_switches`) | `crates/starorg-core/src/state.rs` |
| Profile `[patches] enabled` | `crates/starorg-core/src/state.rs`; contract `Profile.patches_enabled` |
| Lock path | `crates/starorg-core/src/appdirs.rs` |
| Contract types, commands, both mocks | `app/src-tauri/src/contract` (`real/patch_repos.rs`, `mock_patch_repos.rs`; frontend mock `app/src/lib/contract/mock-repos.ts`) |
| Screens | `app/src/components/screens/PatchesScreen.svelte`, `app/src/components/patches/`, Settings -> Network (`app/src/components/settings/PatchReposSection.svelte`), wizard `StepPrefs.svelte`; logic in `app/src/lib/patchrepos.ts`, start notice `app/src/lib/patchReposNotice.ts` |
| CLI | `crates/starorg-cli/src/patch_repo_cmds.rs` (`patches repos`, `patches check`); origin in `patches` from `apply_cmds.rs` |
| ADR | `docs/decisions/own-patch-format.md` |
| Official repo and its CI | new repository `voidput/starorg-codex-patches` |

## Tests

All but the last line run without a network, against a mock transport.

- Parser: a repo file with `[[data]]` or `fill_name` is skipped with its error; `revision`
  reads; `patch-repo.toml` limits, unknown field ignored, `schema` 2 refused, unknown
  `opt_in` id ignored, missing file refuses the repo.
- Address: accepted and refused forms, canonical form, `a-b/c` and `a/b-c` get different
  keys and store folders, duplicate and official address refused on add, an invalid entry in
  `config.toml` is ignored and never requested.
- Order: built-in, official, added, own; `overridden` names the taker and does not warn; two
  writers in one tier are `conflict`; a taker with `target-changed` passes the key down;
  `not-needed` holds it; out-of-range and disabled patches do not compete; `curated_names`
  follows.
- Identity: two repos with the same patch id load side by side; outcomes are not merged;
  reordering added repos changes the patch-set hash; a set without repos keeps today's hash.
- Official copy: replaces the built-in only with a known build in range and a higher
  `revision`; a disabled `<id>` keeps the pair off; repo off or copy unreadable brings the
  built-in back.
- Switches: `disabled` wins over `enabled`; `opt_in` default off; a default change shows in
  the review; Remove drops the repo's ids from channel profiles.
- Paths: a nested file is not taken; a symlink with a patch name, a case collision, a
  device-name stem and a bad stem refuse the repo; nothing outside the two shapes is
  requested.
- Limits: too many files, too large a total, too large a file and a truncated listing are
  refused before the first file request (the mock counts requests).
- Integrity: wrong blob hash, wrong size, changed store file, a store folder of another repo
  or commit, a digest that is not the pin's: old pin kept or repo not loaded, reason shown.
- Missing store with a pin: error shown, built-in applies, the pinned commit is fetched
  again and taken without review only when the digest matches.
- Transport answers: a redirect is "repository moved"; a changed repo id is refused; a rate
  limit answer carries the reset time and stops further requests.
- Check timing, with an injected clock: 6 hours, 30 minutes after a failure, Check now, the
  cap of 5 added repos, a check that ends after 2 requests when nothing changed.
- First add: fetch, review lists every entry, Add pins and leaves the repo off, Cancel
  deletes the candidate and its record.
- Added repo: a candidate is not applied before accept; the review matches the files
  (changed, new, removed, guard dropped, default changed, unreadable file); accept of
  another commit than the one shown is refused.
- Official repo: no request while the compiled-in id is unset; with an id, the candidate is
  pinned at once.
- Master switch off: no request, pinned patches still apply. Repo switch off: no request,
  no apply, store kept. Patch switch off: not applied.
- Old app reading a newer file: that file skipped and listed, the rest applied.
- CLI: `repos add` writes an entry that is off and has no pin; `enable` without a pin
  fails; `accept` without `--yes` changes nothing, `--yes` without `--commit` or with another
  commit is refused; `remove` of the official address fails;
  `patches check` exits non-zero on each kind of error.
- Copy to own patches: the id is made unique; the repo patch is off in this channel only.
- One ignored test against the real official repo. As built, the ignored test
  (`crates/starorg-net/src/patch_repos.rs`, `github_answers`) asks GitHub about
  `voidput/sc-gamedata-dumps` for the commit and tree calls, and the official repo for its
  id, which must equal `OFFICIAL_REPO_ID`.

## Rollout

Done: all five steps, released in app version 1.7.0 (2026-11-29). The official repo is
public, holds `name-fixes`, `quest-items` (copies, `revision = 1`) and the opt-in
`pure-carinite`, its CI uses `patches check`, and `OFFICIAL_REPO_ID` is set, so the app
requests it. One item of the Trust checklist is left and tracked on its own: the CI check
against the latest LIVE text ([#67](https://github.com/voidput/starorg-codex/issues/67)).

1. Core: `revision`, repo rules, origin, `qid`, the order and `overridden`, the store and
   pins, the review diff, mock transport, `patches check`. The ADR update. No network yet.
   Done.
2. Network transport and the master switch; Patches screen grouping. The official repo's
   id was unset at this step. Done.
3. Added repos: add, review, accept, remove; CLI `patches repos`. Done.
4. Official repo with CI and the contribution path (see Contributing to the official repo).
   First content: copies of the text-only built-in patches (`name-fixes`, `quest-items`,
   with `revision = 1`) and one new opt-in patch, `pure-carinite` (not a built-in today).
   Built-in patches with `[[data]]` or `fill_name` stay in the app. When the checklist
   under Trust is done, a release sets `OFFICIAL_REPO_ID` and the official repo goes live
   (the id was set on 2026-11-29, before the LIVE check exists). Done.
5. Docs: user guide (Patches), privacy, this spec to `status: done`. Done.

## Decisions (owner, 2026-11-29)

The five questions the draft left open, as decided:

1. **Master switch: on by default**, and it covers the official repo only. An added repo is
   fetched only after the person adds it.
2. **Signing: none of our own.** TLS to GitHub plus the blob hashes of a pinned commit, as
   for published dumps. Revisit if the official repo ever takes `[[data]]` or `fill_name`.
3. **Hosts: GitHub only.** An address that is not `https://github.com/<owner>/<name>` is
   refused when it is added.
4. **`fill_name` from a repo: no**, not from the official repo either.
5. **Taste packs: one official repo**, with `opt_in` in `patch-repo.toml`.
