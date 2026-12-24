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
- Ideas from a look at comparable companion tools (2026-12-23, no spec yet). The display and
  overlay ones are in [panel designer](../specs/v2-panel-designer.md) and
  [content packs](../specs/v2-content-packs.md); these are the rest:
  - Heading guide: a compass tape with turn, distance, speed and arrival time to a chosen
    point, and TOO LOW / SINK RATE / PULL UP callouts (the pull-up alert exists).
  - Location card: body, latitude and longitude, altitude, next sunrise and sunset there.
    Needs a position source; the game's own `/showlocation` copies one to the clipboard.
  - Grid reference calculator for a latitude and longitude on a body.
  - Day and night calculator for a spot on a planet or moon.
  - Route to a saved place: constant bearing, line of sight, orbital markers; "arrived" inside
    a set distance.
  - Saved places list from recent positions.
  - HDR screenshot converter (JPEG XR to AVIF with a gain map), with named tone profiles.
  - Bridge `/v2`: subscribe by signal pattern with a rate cap per client, pairing prompt,
    revocable tokens, scopes read and control (umbrella P4 already plans tokens and scopes).
  - Overlay performance mode (fewer redraws, effects off), and one hotkey to hide every
    overlay.
  - "What's new" card after an update, until dismissed.
  - Device lights for keyboards and RGB (devices spec covers the driver side).

Plugin ideas from the owner's own scripts (2026-12-24, after 2.0)

- **Joystick slot check** (Devices screen): which stick is in which slot and how many binds it has,
  a warning when a device is missing or the slots moved, and the console command to copy that puts
  them back. Reads `actionmaps.xml`, never writes it. The wanted order is the user's own ("save the
  current one as good"). Never offer the swap while a device is unplugged or shows up twice: the
  game saves it, and the next clean session is wrong. Compare with the joysticks named in Game.log,
  not only with the options table.
- **Contract cooldowns for any contract**: a timer from the game data when a contract ends, a
  notice when it is back, and runs per hour. Contracts shared by a party do not count; after a
  crash the game accepts missions again under a new id.
- **Hang notice** (built-in, needs process access): the game's GPU load drops while its memory stays
  flat and Game.log is silent. A notice with a button, never an action by itself. A full VRAM alone
  is not a sign.
- **Settings and keybind snapshots**: local copies when the game starts and ends, a bind diff, and
  restore only while the game is closed. `USER.cfg` can hold the telemetry passphrase: leave it out.
- **Save a clip on an alert or event** (Linux, low priority).
