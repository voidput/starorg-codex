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
| Refinery | [refinery orders](refinery-orders.md) (on `dev`) |
| Tabs in own windows | display window and overlay (partial: no "right-click a tab for its own window") |
| Health, oxygen, temperature | `actor.*` signals and the built-in **On foot** design with its `foot` panels (the first pass missed it) |

## The split (owner, 2026-12-25)

2.1 is what is built and low risk. 2.2 is what works over the game or writes game files. 2.3
needs StarOrg's servers or a threat-model change. The party and fleet view moved to 2.2 the same
day: the relay already lets the app receive, so it needs no relay change.

### 2.1

On `dev` or in the 2.1 batch: cockpit drafts over MCP, clean look, [radial wheel](radial-wheel.md),
[ore targets](ore-targets.md), Plugins setup step, stream sounds, Navigation page,
[mission places](mission-places.md), Lab links, refinery orders on the bridge, Developer tools
plugin, ace pilot chance, overlay links, `--max-connections`, Dumper's Repo upload.

Joins when its review is clean: Ctrl+K over items, ships, missions and settings with Explorer
backlinks and the remaining Lab links; [alert sounds on a paired device](alert-sounds.md); the
`blueprint` and `wikelo` MCP tools ([crafting](crafting-data.md), [Wikelo](wikelo-trades.md)).

### 2.2

| Feature | Spec | Needs first |
|---|---|---|
| Live navigation: guidance, heading strip, radar | [navigation](nav-game-overlay.md) | owner's `/showlocation` check on Nyx I |
| Whole stream overlays | [overlay designer](overlay-designer.md) | - |
| Settings backup | `v2-settings-backup-plugin.md` | - |
| Window over the game | [navigation](nav-game-overlay.md) | overlay designer; a trial on KDE and Windows |
| Party and fleet view on the relay (owner, 2026-12-25: moved here from 2.3) | [relay party fleet](relay-party-fleet.md) | no relay change; the owner's in-game checks of downed, revived and dead; in 2.3 its data comes from the relay plugin |
| Hangar and zone timers, then their sounds | [timers](v21-timers-sounds-links.md) | voice lines: owner's OK on credits |
| What changed this patch, for own ships and blueprints | [timers and links](v21-timers-sounds-links.md) | - |
| Flight model fix | [flight model blocks](flight-model-blocks.md) | in-game Gladius roll test |
| Patch repo check against LIVE text ([#67](https://github.com/voidput/starorg-codex/issues/67)) | - | - |
| Drop the `starorg-strings` names | [decision](../../decisions/rename-to-starorg-codex.md) | - |
| Ship deck map, trial only | [ship deck map](ship-deck-map.md) | - |

### 2.3

| Feature | Spec | Needs first |
|---|---|---|
| Plugin sandbox, and the relay as a plugin installed from GitHub (owner, 2026-12-25: the relay is no built-in from 2.3 on; 2.1 and 2.2 keep it; the four team panels stay and are empty until it is installed) | [plugin sandbox](plugin-sandbox.md), [relay plugin](relay-plugin.md) | owner: three repositories, a plugin signing key, the Store answer; the party and fleet work, which it builds on |
| StarOrg sign-in live ([#18](https://github.com/voidput/starorg-codex/issues/18)) | - | the host; before the next two |
| Ops calendar through the Discord bot | [ops calendar](ops-calendar.md) | sign-in, an ops API |
| StarOrg Tools panels | [timers and links](v21-timers-sounds-links.md) | sign-in, bot scopes |
| Ship deck map | [ship deck map](ship-deck-map.md) | the 2.2 trial |
| Private patch repos ([#64](https://github.com/voidput/starorg-codex/issues/64)) | - | - |
| Ordnance, paints and law text | - | - |
| Mining auto-read | [mining auto-read](mining-auto-read.md) | the `screen` permission in the [threat model](v2-threat-model.md) |

Any release, when unblocked: community packs
([#167](https://github.com/voidput/starorg-codex/issues/167), the designs repo is not public) and
Sedona's missing lines ([#168](https://github.com/voidput/starorg-codex/issues/168), voice and credits).

## Not taken

- "Right-click a tab for its own window": small, belongs to the
  [display window](telemetry-display-window.md) spec's multi-display work, not here.
