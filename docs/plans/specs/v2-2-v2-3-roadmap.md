---
title: "2.2 and 2.3: gaps from a companion-app comparison"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
---

# 2.2 and 2.3: gaps from a companion-app comparison

**Where the ideas come from.** A review (2026-12-25) of another fan companion app's feature list
(closed licence, Windows only, built for a touch display): features only. No code, data,
wording or assets of it are used. Codex was checked by searching this repo, not by running it.

## Already covered (no work)

| Feature there | Here |
|---|---|
| Quantum card, missile lock warning, shield faces | Telemetry alerts; the designer's shield and ship elements |
| Voice alerts in chosen voices | Voice packs (1.13) |
| Ship wheel, MFDs, touch buttons | Actions panel with action states; designer button, selector, stepper |
| Contracts with pay and blueprint rewards | `contract`, `reward_pools` |
| Scan number to rock | `scan_signature`, Mining -> signature lookup |
| Refinery | [refinery orders](refinery-orders.md) (branch not pushed) |
| Tabs in own windows | display window and overlay (partial: no "right-click a tab for its own window") |
| Health, oxygen, temperature | `actor.*` signals and the built-in **On foot** design with its `foot` panels (the first pass missed it) |

## The split

2.2 needs no new trust, permission, host API or protocol: data and UI on what exists. 2.3
needs something outside this repo (a StarOrg host API, a relay message) or a threat-model
change.

| Release | Feature | Spec | Why there |
|---|---|---|---|
| 2.1 (moved up, on `dev`) | Blueprint hunt -> ore targets | [ore targets](ore-targets.md) | frontend on Plan materials and Mining; no plugin host |
| 2.1 (moved up, on `dev`) | Radial wheel element + wheel content pack | [radial wheel](radial-wheel.md) | one new designer element; the actions exist |
| ~~2.2~~ | ~~On-foot HUD panel pack~~ | [on-foot HUD](on-foot-hud.md) | already shipped as the **On foot** design: no work |
| 2.2 spike, 2.3 build | Ship deck map opened from a key (owner ask) | [ship deck map](ship-deck-map.md) | data not proven: decks and markers from the interior export need a spike |
| 2.3 | Ops calendar (StarOrg) | [ops calendar](ops-calendar.md) | needs a StarOrg host API and sign-in ([#18](https://github.com/voidput/starorg-codex/issues/18)) |
| 2.3 | Party fleet on the relay | [relay party fleet](relay-party-fleet.md) | needs a relay message and a subscriber role (today publish only) |
| 2.3 (spec), build later | Mining auto-read (screen OCR) | [mining auto-read](mining-auto-read.md) | new `screen` permission in the [threat model](v2-threat-model.md); biggest privacy job |

Order inside a release: as listed. Each item gets its own branch and PR; tracking issues to be
created (none exist yet).

## Not taken

- "Right-click a tab for its own window": small, belongs to the
  [display window](telemetry-display-window.md) spec's multi-display work, not here.
