---
title: Ops calendar (StarOrg)
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# Ops calendar (StarOrg)

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.3. Draft: needs owner answers and a
StarOrg host API before any code.

## What the player gets

A panel and a data source: an org officer posts an op (title, time, place, notes) with role
slots (pilot, gunner, miner, medic, ... with counts); members see upcoming ops, sign up for a
slot, and get a notice 15 minutes before (app notification, and the display window if open).

## Shape

- **Source of truth:** StarOrg Tools (the org site), not this app. The app reads and writes
  through a StarOrg API with the user's StarOrg sign-in (PKCE, `starorg-net/src/starorg`).
- **Signals:** a read-only `org.ops.next` (title, starts_at, my slot) for designer panels.
- **Notice:** local timer from the cached list; works offline once fetched.
- **Plugin or built-in:** built-in data source behind the existing sign-in; a designer panel in
  the built-in pack.

## Through the Discord bot (owner, 2026-12-25)

The org's Discord bot (SC-ORG-BOT) may be integrated further if that helps: it already knows the
org's members and roles, and it is where most ops are announced. To check before the API is
designed:

- The bot's service owns the op and serves the API; the app reads and writes the same record.
- An op posted in either place shows in the other, with the same role slots and sign-ups.
- Who may post follows the Discord roles the bot already checks.
- The app still needs to know who the player is, so sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18))
  stays needed for sign-ups. The app never holds a bot token.

## Blocked on

- StarOrg sign-in being enabled by the host ([#18](https://github.com/voidput/starorg-codex/issues/18)).
- An ops API on the StarOrg host (list, create, sign up, withdraw), with org roles deciding who
  may post. Lives in the StarOrg repo, not here.

## Open (owner)

1. Who may post: org officers only, or any member?
2. Times: stored UTC, shown local; repeat ops (weekly) in v1 or not?
3. Discord: the bot may be used (above). Is a Discord event made for each op too?
4. The 15-minute notice: fixed, or per user?
5. Privacy: the member list of a slot is visible to the org only; confirm and add to
   `docs/privacy.md`.
