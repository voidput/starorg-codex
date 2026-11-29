---
title: Later
tags: [docs, plans, later]
updated: 2026-11-14
---

# Later

- v1.1+: ideas from the spec open questions (§16).
- Private patch repos with a deploy key ([#64](https://github.com/voidput/starorg-codex/issues/64); asked 2026-11-29, no spec yet). Today a
  patch repo must be public: the app asks GitHub's API without a token (see
  [patch repos](../specs/patch-repos.md)). The idea: an org keeps its patches in a private
  repo and gives members a read-only key.
  - What it needs: a deploy key is an SSH key, and GitHub's API and `raw.githubusercontent.com`
    do not take one. So a second transport that reads the repo over git + SSH (a pure-Rust
    git client in `starorg-net`, or the system `git`), behind the same `PatchRepoTransport`
    trait. The other way is a fine-grained read-only token for the API, which keeps today's
    transport; decide between the two first.
  - Storage: the key in the OS keyring, never in `config.toml`, never in a diagnostics
    report or log. One key per repo. The repo entry records only that a key exists.
  - Trust stays as for added repos: every update waits for a review, text only, the same
    limits and pins. The numeric repo id is not available over SSH, so identity would rest
    on the address, the host key (pinned to GitHub's published keys) and the pinned commit.
  - App: "This repository is private" in the Add dialog, a place to paste or pick the key,
    and clear errors (key refused, no access, repo gone). CLI stays without network.
  - Privacy note: a request with a key is no longer anonymous; `docs/privacy.md` must say so.
  - Open: key or token; how an org hands the key to members (a shared read-only key is
    readable by every member); whether StarOrg could hand it out per member; rotation.
