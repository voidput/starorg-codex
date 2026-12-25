---
title: StarOrg Codex
tags: [docs]
updated: 2026-12-23
---

# StarOrg Codex

## Guides
- [[user-guide|User guide]] ([plain](user-guide.md))
- [[linux|Linux: install, PATH, Wine prefix, troubleshooting]] ([plain](linux.md))
- [[windows|Windows: install, Store, signing, troubleshooting]] ([plain](windows.md))
- [[privacy|Privacy policy]] ([plain](privacy.md))
- [[updates|Updates: check, install, signing]] ([plain](updates.md))
- [[mcp|Local MCP server (experimental)]] ([plain](mcp.md))
- [[enemy-drops|Enemy drops: which NPCs carry an item, and how far the data goes]] ([plain](enemy-drops.md))
- [[telemetry-alerts|Live telemetry alerts: rules, when they fire, what differs from sc-telemetry]] ([plain](telemetry-alerts.md))
- [[telemetry-qt-floor|Quantum floor: the cockpit's lowest altitude for quantum travel, how it is estimated and its limits]] ([plain](telemetry-qt-floor.md))
- [[telemetry-controls|Live telemetry control states: the action-state map, what a button shows, ship capabilities]] ([plain](telemetry-controls.md))
- [[telemetry-bridge|Telemetry bridge: the local HTTP routes the app serves, and the ones it does not]] ([plain](telemetry-bridge.md))
- [[telemetry-lan-view|LAN view: Live telemetry on your phone or tablet, pairing, what a device sees, action gates]] ([plain](telemetry-lan-view.md))
- [[telemetry-overlay|Stream overlay (OBS): Browser Sources on this PC, what each switch serves, limits]] ([plain](telemetry-overlay.md))
- [[telemetry-missions|Live telemetry missions: contracts, cooldowns, earnings, server health and stats]] ([plain](telemetry-missions.md))
- [[content-packs|Content packs: sounds, looks and panels you add, the checks, export]] ([plain](content-packs.md))
- [[telemetry-designer|Designer: your own panels, looks and screen designs, Cockpit view, sharing]] ([plain](telemetry-designer.md))
- [[uninstall|Uninstall: back to stock, remove, delete data]] ([plain](uninstall.md))

## Maintainers
- [[release|Release process]] ([plain](release.md))
- [[release-notes-2.0.0|Release notes 2.0.0 (draft)]] ([plain](release-notes-2.0.0.md))
- [[ci|CI and security checks]] ([plain](ci.md))
- [[windows-test-checklist|Windows real-install test checklist]] ([plain](windows-test-checklist.md))
- [[store-listing|Microsoft Store listing draft]] ([plain](store-listing.md))

## Plans
- [[plans/specs/starorg-codex-v1|v1 spec]] ([plain](plans/specs/starorg-codex-v1.md))
- [[plans/specs/starorg-codex-v1-addendum|v1 addendum: dumps, LUG hooks, Smart Citizen import, StarOrg Tools sync, fleet and ships, dev mode (explorer item finder, assets, memory limit), strings grouping and owners, gamedata port, local MCP server, stale reasons, blueprint markers, quest item hints]] ([plain](plans/specs/starorg-codex-v1-addendum.md))
- [[plans/specs/model-print|Model export: 3D print processing (experimental)]] ([plain](plans/specs/model-print.md))
- [[plans/specs/obtain-hints|Obtain hints: where to get it, in descriptions]] ([plain](plans/specs/obtain-hints.md))
- [[plans/specs/missing-names|Missing names: names for item keys stock lacks, and a raw-key guard]] ([plain](plans/specs/missing-names.md))
- [[plans/specs/live-telemetry|Live telemetry (experimental): the game's local gRPC service in the app]] ([plain](plans/specs/live-telemetry.md))
- [[plans/specs/patch-repos|Patch repos: patches from git repositories, without an app update]] ([plain](plans/specs/patch-repos.md))
- [[plans/specs/mcp-standalone|Standalone MCP: game data from the published dumps, UEX and the wikis, no install needed]] ([plain](plans/specs/mcp-standalone.md))
- [[plans/specs/flight-model-blocks|Flight model blocks: boost from the block the game uses]] ([plain](plans/specs/flight-model-blocks.md))
- [[plans/specs/crafting-data|Crafting data: recipes, quality and blueprint sources in the MCP server]] ([plain](plans/specs/crafting-data.md))
- [[plans/specs/wikelo-trades|Wikelo trades: what he wants, what he gives, what changed]] ([plain](plans/specs/wikelo-trades.md))
- [[plans/specs/sc-telemetry-port|Port sc-telemetry and its local bridge into the app]] ([plain](plans/specs/sc-telemetry-port.md))
- [[plans/specs/telemetry-relay|Telemetry relay: share chosen live data with a team's own relay]] ([plain](plans/specs/telemetry-relay.md))
- [[plans/specs/telemetry-xeon-port|Live telemetry page: more live info (ship, location, farm, session, long-term stats)]] ([plain](plans/specs/telemetry-xeon-port.md))
- [[plans/specs/telemetry-display-window|Telemetry display: a second window for the Corsair Xeneon Edge]] ([plain](plans/specs/telemetry-display-window.md))
- [[plans/specs/telemetry-lan-view|LAN view: Live telemetry on your own phone or tablet (opt-in actions per device)]] ([plain](plans/specs/telemetry-lan-view.md))
- [[plans/specs/telemetry-interactive-cockpit|Interactive cockpit: stateful controls, panels, layouts, windows and sharing]] ([plain](plans/specs/telemetry-interactive-cockpit.md))
- [[plans/specs/obs-overlay|Stream overlay: a local-only OBS view of Live telemetry]] ([plain](plans/specs/obs-overlay.md))
- [[plans/specs/telemetry-refinery-atc|Live telemetry: refinery done, ATC place hint, missile lamp and quantum fuel checks]] ([plain](plans/specs/telemetry-refinery-atc.md))
- [[plans/specs/first-seen-version|Added in: the game version that added a blueprint or mission]] ([plain](plans/specs/first-seen-version.md))
- [[plans/specs/telemetry-displayinfo|Live telemetry: the displayinfo line and this PC's fps]] ([plain](plans/specs/telemetry-displayinfo.md))
- [[plans/specs/mission-rep-all-factions|Mission reputation: every faction a contract changes]] ([plain](plans/specs/mission-rep-all-factions.md))
- [[plans/specs/telemetry-port-discovery|Live telemetry: find the game's port and passphrase (Windows: never sees the game)]] ([plain](plans/specs/telemetry-port-discovery.md))
- [[plans/specs/settings-tree|Settings tree, Live telemetry quick settings and the bridge's root page]] ([plain](plans/specs/settings-tree.md))
- [[plans/specs/cockpit-group|Cockpit group in the sidebar]] ([plain](plans/specs/cockpit-group.md))
- [[plans/specs/mission-rep-toggles|Mission reputation: per-faction title tag and affinity]] ([plain](plans/specs/mission-rep-toggles.md))
- [[plans/specs/cockpit-ship-model|Cockpit: the current ship in 3D]] ([plain](plans/specs/cockpit-ship-model.md))
- [[plans/specs/alert-sounds|Alert sounds: per-alert choice, volumes, own files and Game.log event sounds]] ([plain](plans/specs/alert-sounds.md))
- [[plans/specs/refinery-orders|Refinery orders: your work orders with a countdown, marked READY from Game.log]] ([plain](plans/specs/refinery-orders.md))
- [[plans/specs/blueprint-plan-materials|Blueprints Plan: summed materials]] ([plain](plans/specs/blueprint-plan-materials.md))
- [[plans/specs/maker-theme|Ship maker theme: the accent and cockpit frames follow your ship's maker]] ([plain](plans/specs/maker-theme.md))
- [[plans/specs/apply-on-game-close|Apply when the game closes, and always apply automatically when needed]] ([plain](plans/specs/apply-on-game-close.md))
- [[plans/specs/v2-plugin-framework|2.x: plugin framework and device integrations (draft)]] ([plain](plans/specs/v2-plugin-framework.md))
- [[plans/specs/v2-threat-model|2.x plugin framework threat model]] ([plain](plans/specs/v2-threat-model.md))
- [[plans/specs/v2-signals|2.x signals: the catalogue and the bus (P1)]] ([plain](plans/specs/v2-signals.md))
- [[plans/specs/v2-plugin-host|2.x plugin host: manifests, dependencies, lifecycle and grants (P2)]] ([plain](plans/specs/v2-plugin-host.md))
- [[plans/specs/v2-telemetry-plugin|2.x Live telemetry as a built-in plugin (P2)]] ([plain](plans/specs/v2-telemetry-plugin.md))
- [[plans/specs/v2-bridge-and-mcp-plugins|2.x the telemetry bridge and the MCP server as built-in plugins (P2)]] ([plain](plans/specs/v2-bridge-and-mcp-plugins.md))
- [[plans/specs/v2-devices-and-bindings|2.x devices and bindings (P3)]] ([plain](plans/specs/v2-devices-and-bindings.md))
- [[plans/specs/v2-virpil-leds|2.x Virpil LEDs: the first device plugin (P3)]] ([plain](plans/specs/v2-virpil-leds.md))
- [[plans/specs/v21-timers-sounds-links|2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links]] ([plain](plans/specs/v21-timers-sounds-links.md))
- [[plans/specs/v2-plugin-repo-structure|2.x plugin repo structure: built-ins, third-party repos and the plugin index]] ([plain](plans/specs/v2-plugin-repo-structure.md))
- [[plans/specs/v2-panel-designer|2.x panel designer: user-made panels, looks and overlays]] ([plain](plans/specs/v2-panel-designer.md))
- [[plans/specs/v2-content-packs|2.x content packs: user-added sounds, looks, panels and layouts]] ([plain](plans/specs/v2-content-packs.md))

## Repo (outside the vault, plain links only)
- [README](../README.md) · [Contributing](../CONTRIBUTING.md) · [Agent and repo guide](../AGENTS.md) · [Patches and pull requests](../PATCH.md) · [Code of Conduct](../CODE_OF_CONDUCT.md) · [Security policy](../SECURITY.md)
- [License (MIT)](../LICENSE) · [Third-party notices](../THIRD_PARTY_NOTICES.md) (generated by `scripts/gen-notices.sh`)
- [App (Tauri + Svelte) README](../app/README.md) · [starorg-gamedata README](../crates/starorg-gamedata/README.md) · [Changelog](../CHANGELOG.md)

## Decisions
- [[decisions/tauri-svelte-ui|Tauri + Svelte UI]] ([plain](decisions/tauri-svelte-ui.md))
- [[decisions/starbreaker-as-library|StarBreaker as a library]] ([plain](decisions/starbreaker-as-library.md))
- [[decisions/own-patch-format|Own patch format]] ([plain](decisions/own-patch-format.md))
- [[decisions/rename-to-starorg-codex|Rename to starorg-codex (0.3.0)]] ([plain](decisions/rename-to-starorg-codex.md))
- [[decisions/hid-library|HID library for device lights]] ([plain](decisions/hid-library.md))

## Board
- [[plans/now/todo|Now]] ([plain](plans/now/todo.md)) · [[plans/next/backlog|Next]] ([plain](plans/next/backlog.md)) · [[plans/later/ideas|Later]] ([plain](plans/later/ideas.md))
