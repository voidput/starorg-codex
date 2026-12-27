---
title: "Private patch repos: an org's patches in a private GitHub repository"
tags: [docs, plans, specs]
status: active
updated: 2026-12-27
---

# Private patch repos: an org's patches in a private GitHub repository

Issue [#64](https://github.com/voidput/starorg-codex/issues/64), 2.3 in the
[2.2 and 2.3 roadmap](v2-2-v2-3-roadmap.md). Extends [patch repos](patch-repos.md), which lists
private repositories as a non-goal ("no tokens are stored for this"); this spec lifts that one
non-goal and changes nothing else there: same trust, same review of every update, same limits,
pins, text-only content and master switch.

A first cut was written on `feat/patch-repos-and-legacy` (commit `f062ca33` and the work after
it, parked by `40c47d57` because it had no spec). It is the base of this spec; the parts kept,
changed and added are marked in Structure.

## Objective

An org keeps its patches in a private GitHub repository. Each member adds it in the app with the
address and a read-only access token. The app reads that repository with the token, the same way
it reads a public one, and nobody else (no log, no report, no other host) ever sees the token.

Who: org leads who do not want their org's text (names, labels, callouts) public, and their
members. Success: a member pastes address and token once, reviews and switches the repo on, and
gets updates for review as with a public repo; a wrong, expired or too-narrow token says which
one of those it is, without repeating the token.

### Decisions

1. **A fine-grained personal access token, not an SSH deploy key.** The patch-repo transport
   talks to GitHub's REST API over HTTPS; an SSH key needs a second transport (a git client) and a
   pinned host key, for no gain to the user. A fine-grained token (`github_pat_…`) is the only
   GitHub token that can be limited to reading one repository (permission *Contents: Read-only*,
   *Repository access: Only select repositories*). Classic tokens (`ghp_…`), OAuth and app tokens
   and SSH keys are refused before any request, because each can do more than read one
   repository. A deploy key stays in [ideas](../later/ideas.md) if an org asks for it.
2. **How a user adds one.** Patches > **Add repository**: the address as today, a box
   **This repository is private**, and when ticked an **Access token** field (a password field,
   never echoed back). **Fetch** sends address and token to the backend; the Fetch uses it
   directly, and it waits in memory for that preview's **Add** only: tied to its own Fetch and
   the commit that Fetch showed, for at most 10 minutes. Add takes it out first, so every way
   out of Add forgets it; a failed Add leaves a mark that refuses a later Add of that preview
   (never done as public), and the dialog then deletes what was fetched and asks for the token
   again. Cancel, closing the dialog or a failed Fetch forgets it too. A listed repo gets **Access token** in its header: paste a new token (it becomes
   private), **Test** a token without saving it, or **Delete token** (it is read as public again).
3. **Where the token is kept.** In the app's existing token store, the same one as the Dumper's
   Repo key (`tp_…`), the UEX token and the relay sign-in (`app/src-tauri/src/tokens.rs`,
   `KeyringOrFile`): the OS keyring (Windows Credential Manager, the Secret Service on Linux),
   or an owner-only file in the app's config folder (`starorg-tokens/`) when there is no keyring.
   On Windows that file gets no owner-only access list, so a patch repo's token is never written
   there: when Credential Manager does not take it, saving is refused (other slots unchanged).
   One entry per repo, named `patch-repo-<128 bits of SHA-256 of the repo key>` so no address
   text becomes a file name. `config.toml` records only `private = true` on the repo's entry.
   Add writes the entry (with `private = true`) first and the token second, and drops the entry
   when the token cannot be saved: a stop between the two leaves a repo whose token is missing
   (its row says so), never a stored token that no entry names. A private repo's download
   folder is made owner-only (0700) on Unix before anything is downloaded into it.
   Never in `config.toml` in clear text, `app.json`, the log, the Activity list, diagnostics, a
   doctor line, contract samples, a view sent to the window, an error message, or the copies the
   settings-backup plugin makes (that plugin copies the game's `user/` folder only, never the
   app's config folder; see [settings backup](v2-settings-backup-plugin.md)).
4. **Hosts.** HTTPS only. GitHub only: the address must be `https://github.com/<owner>/<name>`
   as for public repos. The token goes in the `Authorization` header of requests to
   `api.github.com` only; a private repo's files come from the API's contents address
   (`/repos/<owner>/<name>/contents/<path>?ref=<commit>`), never from
   `raw.githubusercontent.com`. One transport per private repo, bound to its address: a request
   for any other repository, or any address outside the API host, through it is refused before
   it is sent. Test checks the repository's full name and stored id, as a download does. **No redirect is followed**
   (as today, `max_redirects(0)`), so the token is never sent to a host a redirect names; a
   redirect is the error "repository moved". Other hosts (GitLab, Gitea) stay out (patch repos
   spec, Decisions).
5. **Missing token.** A repo marked private whose token is gone (another PC, a wiped keyring) is
   **never requested without it**: its row says "its access token is not on this PC; paste it
   again with Access token", and the other repos are checked as usual.
6. **Errors.** 401: "GitHub refused the access token (expired or deleted?); paste a new one".
   403 (not a rate limit): "the access token may not read this repository (it needs Contents:
   Read-only)". 404: "not found on GitHub with this access token (it may not cover this
   repository, or the repository is gone)". A rate limit stays its own error. None holds the
   token; a bad token's shape error never repeats what was pasted.
7. **Removal.** Remove deletes the token slot first, on every remove (the `private` flag may
   have been lost by a hand edit or an older `config.toml`), then the entry; if the token cannot
   be deleted, a private repo is not removed and the error says where the token may still be
   (keyring or app folder). A repo not marked private is removed anyway (a locked or missing
   keyring never keeps it); Activity then says a token saved for that address, if there ever was
   one, could not be checked, and how to delete it later. Delete
   token removes it and clears `private`.
8. **Store build.** The same feature: patch repos and the token store are in the Store build
   already, and Windows Credential Manager works for a packaged app. Nothing behind the `store`
   feature. The keyring check on a Store install is a manual line in the Windows checklist.
9. **Command line.** The CLI never connects and never opens the keyring. `patch-repo list` marks
   a private repo `(private)` (and `"private": true` in `--json`); `patch-repo add` adds public
   repos only, as today; `patch-repo remove` refuses a private repo and says to remove it in the
   app, which also deletes its token (otherwise a token would stay behind that nothing names).
10. **Privacy.** A request with a token is no longer anonymous: GitHub knows which account's
    token read the repo. [Privacy](../../privacy.md) says so on the patch repositories row.

### Threat-model delta

New threat T20 in [the threat model](v2-threat-model.md) (rule R38): a token leaking through a log,
a report, a redirect, the window or a request to the wrong repository; a token with more rights
than reading one repository; a private repo read without its token.

## Commands

```sh
# Rust: core, net transport, app contract and the real backend's patch-repo test
bash heavy.sh cargo test --locked --no-fail-fast -p starorg-core --lib -- source::patch_repo config::
bash heavy.sh cargo test --locked --no-fail-fast -p starorg-net -- patch_repos
bash heavy.sh cargo test --locked --no-fail-fast -p starorg-codex-app --lib -- contract:: tokens::
bash heavy.sh cargo test --locked --no-fail-fast -p starorg-codex-app --test real_patch_repos
bash heavy.sh cargo test --locked --no-fail-fast -p starorg-cli --test patch_repos
bash heavy.sh cargo clippy --locked -p starorg-core -p starorg-net -p starorg-cli -p starorg-codex-app --all-targets -- -D warnings
cargo fmt --all --check
# Contract samples (generated, never hand-edited)
UPDATE_CONTRACT_SAMPLES=1 bash heavy.sh cargo test --locked -p starorg-codex-app --lib -- contract::tests::samples_match_the_committed_file
# App
cd app && npm ci && npm run check && npm test
```

## Structure

| Where | What | From the first cut |
|---|---|---|
| `crates/starorg-core/src/source/patch_repo.rs` | `RepoToken` (parse: fine-grained only, no `Debug` of the text, no `Serialize`); `record_failure` for a check that stops before any request | kept |
| `crates/starorg-core/src/config.rs` | `RepoEntry.private` (skipped when false); `PatchRepos::is_private` | kept |
| `crates/starorg-net/src/patch_repos.rs` | `GitHubPatchRepos::with_token(addr, token)`: one address, `Authorization: Bearer` (marked sensitive) to the API host only, files over the contents address, `classify` with token words | kept; redirect-with-token test added |
| `app/src-tauri/src/tokens.rs` | `Slot::PatchRepo(u128)`, `Slot::patch_repo(key)` | kept |
| `app/src-tauri/src/contract/real/patch_repos.rs` | `RepoTokens` (store + Add dialog's waiting token), transport per repo, missing-token row error, Add/Remove/`set_repo_token`, `test_repo_token` | kept; `test_patch_repo_token` added |
| `app/src-tauri/src/contract/{mod,types,mock,mock_patch_repos}.rs` | `PatchRepoView.private`; `RepoUrlRequest.token`; `RepoTokenRequest`; commands `set_patch_repo_token`, `test_patch_repo_token`; `Debug` that prints `[redacted]` | kept; test command added |
| `app/src/components/patches/` | Add dialog's private box and token field; `RepoTokenDialog` (save, test, delete); `RepoTokenHelp`; *Private* badge in `RepoHeader` | kept; Test button added |
| `app/src/lib/patchrepos.ts`, `lib/contract/*` | `tokenProblem` (same rule as Rust), flow keeps the token only until Fetch | kept |
| `crates/starorg-cli/src/patch_repo_cmds.rs` | `(private)` in list, remove refused | kept |
| Docs | [user guide](../../user-guide.md) Patch repositories, [privacy](../../privacy.md), this spec, threat model T20, roadmap, backlog | new |

## Style

As the patch repos spec: plain words in the UI, errors that say what to do next, no jargon beyond
"access token". The token field is `type="password"`, `autocomplete="off"`, `spellcheck=false`.
Every type that can hold a token has a hand-written `Debug` that prints `[redacted]`. The token is
read from the store only where a transport is made and nowhere else.

## Testing

- Core: `RepoToken::parse` takes a fine-grained token, trims it, refuses classic tokens, SSH keys,
  short ones, header injection (`\r\n`) and over-long text, with errors that never hold the input;
  `Debug` shows no token.
- Net, against a loopback stand-in for GitHub (the existing `Server` in
  `starorg-net/src/patch_repos.rs` tests): with a token every request goes to the API host with
  `Authorization: Bearer <token>`, files too; another address through the same transport is
  refused before any request; a public transport sends no `Authorization`; a 302 to a second
  loopback server is an error and that server gets no request at all (so no token); 401, 403 and
  404 answers are the token messages and none holds the token.
- App, the real backend against `MemTransport` with an in-memory token store
  (`tests/real_patch_repos.rs`): the token waits in memory until Add and Cancel forgets it; after
  Add it is in the store, under the repo's slot, and used for that repo only; it is in no file
  under the config or data folders, no view, no `Debug`, the diagnostics text or the Activity log;
  with the token gone the repo is not requested and its row says why; Test with a token makes
  requests and stores nothing; Delete token and Remove delete the secret.
- Contract: mock and real agree on `private`; samples hold no token.
- App (`node --test`): `tokenProblem` mirrors Rust; the Add flow sends the token only when the box
  is ticked and empties the field after Fetch.
- Headless screenshot of Patches with a private repo row and the Access token dialog.

## Boundaries

- Always: token only in the token store and in the one header of a request to `api.github.com`
  for its own repository; redacted `Debug` on every holder; no redirect followed; a private repo
  never requested without its token.
- Ask first: deploy keys or any SSH transport; hosts other than GitHub; tokens that are not
  fine-grained; handing out tokens through StarOrg Tools.
- Never: the token in `config.toml`, logs, Activity, diagnostics, samples, views, errors or
  backups; sending it to `raw.githubusercontent.com` or any host a redirect names; the CLI or MCP
  opening the keyring.

## Security review (2026-12-27)

A review of the branch found no leak (0 critical, high or medium). Fixed before merge, each with
a failing test first:

| # | Finding | Change |
|---|---|---|
| 1 | A token could outlive its entry: Remove deleted it only while `private = true` was in `config.toml`; Add saved it before the entry; the CLI checked `private` outside the lock | Remove deletes the slot on every remove (strict for a private repo, best effort with an Activity line for a public one); Add writes the entry first, drops it when the save fails, forgets the token when the entry appeared meanwhile; CLI remove uses `repo::remove_public`, which decides under the removal's lock |
| 2 | The waiting token was not forgotten on every exit, never expired, and checks could use it | Fetch gets the token directly, only Add reads the waiting one; Add takes it out first; a failed Add refuses a later Add of that preview; 10-minute expiry; the dialog always deletes what was fetched before forgetting it |
| 3 | A failing Fetch could drop a newer Fetch's token | Each Fetch is numbered; the token is for the commit its Fetch showed |
| 5 | Windows fallback file has no owner-only access list | A patch repo's token is never written to it on Windows |
| 6 | Address errors quoted owner and name, so a token pasted there was repeated | Parts that start like a GitHub token get a fixed phrase |
| 7 | The transport would send the token to any address a caller built | It refuses anything outside its API host while it holds a token |
| 9 | Test did not check the repository's identity | Full name and stored id, as a download |
| 11 | Request types serialized the token | `skip_serializing` on both token fields |
| 12 | A private repo's downloaded files were world-readable under a 0755 folder | 0700 on Unix |

Accepted, left open:

- (4) The token is not zeroed in memory after use (`String`, no `zeroize`): any process that can
  read the app's memory has the user's rights and can read the keyring too.
- (8) Proxy settings from the environment (`HTTPS_PROXY`) apply as for every other request; a
  proxy the user set sees the request inside TLS only if it terminates TLS, which needs a trust
  root the user installed.
- (10) Any window of the app may call the token commands; there is no per-window command list.
  The overlay and display windows load the app's own pages only.

## Open questions (owner)

1. Rotation: GitHub fine-grained tokens expire (default 30 days, up to a year, or never if the org
   allows it). Warn before expiry? The API does not tell expiry without an extra call; proposed:
   no warning, the 401 message is enough for now.
2. Sharing: one token per org shared with every member is readable by every member and lets each
   read the repo. Proposed: say so in the user guide; per-member tokens are the org's choice.
3. Should a private repo's name show in diagnostics' doctor lines (today the key of added repos
   can appear in log lines)? Proposed: yes, the name is not a secret; only the token is.
