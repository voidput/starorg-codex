---
title: Party fleet on the relay
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# Party fleet on the relay

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.3. Builds on the
[telemetry relay](telemetry-relay.md), which today only publishes (`role:"pub"`) and leaves
seeing the team to the relay's own web UI.

## What the player gets

A **Party** panel (app, display window, designer element): each teammate on the team's relay
with their ship, hull and shield share, and a **beacon** (a teammate's "need help" with place
and a short note) that raises an alert. Everything stays on the team's own relay: no central
server, nothing sent unless the relay group for it is on.

## Shape

- **Receive:** the app joins as `role:"sub"` (new) and reads member frames for the groups the
  team publishes. Groups already exist (`starorg-relay/src/groups.rs`); ship, hull and shield
  are in them.
- **Beacon:** a new message kind, sent only by a press (player-initiated, threat model T8/T9),
  with a time to live; receivers show it until it expires or is cancelled.
- **Signals:** `party.members[]`, `party.beacon` for the designer.

## Open (owner)

1. Does the relay accept a subscriber role from the app, or only from its web UI? (relay
   repo change)
2. Beacon content: place name only, or coordinates when known?
3. Max team size shown (default 12).
4. Does receiving need its own switch apart from sending (default: yes, off).
