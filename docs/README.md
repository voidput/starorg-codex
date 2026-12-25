---
title: StarOrg Codex docs
tags: [docs]
updated: 2026-12-23
---

# StarOrg Codex docs

## Guides

- [User guide](user-guide.md)
- [Linux: install, PATH, Wine prefix, troubleshooting](linux.md)
- [Windows: install, Store, signing, troubleshooting](windows.md)
- [Privacy policy](privacy.md)
- [Updates: check, install, signing](updates.md)
- [Local MCP server (experimental)](mcp.md)
- [Enemy drops: which NPCs carry an item, and how far the data goes](enemy-drops.md)
- [Live telemetry alerts: rules, when they fire, what differs from sc-telemetry](telemetry-alerts.md)
- [Quantum floor: the cockpit's lowest altitude for quantum travel, how it is estimated and its limits](telemetry-qt-floor.md)
- [Live telemetry control states: the action-state map, what a button shows, ship capabilities](telemetry-controls.md)
- [Telemetry bridge: the local HTTP routes the app serves, and the ones it does not](telemetry-bridge.md)
- [LAN view: Live telemetry on your phone or tablet, pairing, what a device sees, action gates](telemetry-lan-view.md)
- [Stream overlay (OBS): Browser Sources on this PC, what each switch serves, limits](telemetry-overlay.md)
- [Live telemetry missions: contracts, cooldowns, earnings, server health and stats](telemetry-missions.md)
- [Content packs: sounds, looks and panels you add, the checks, export](content-packs.md)
- [Designer: your own panels, looks and screen designs, Cockpit view, sharing](telemetry-designer.md)
- [Uninstall: back to stock, remove, delete data](uninstall.md)

## Maintainers

- [Release process](release.md)
- [Release notes 2.0.0 (draft)](release-notes-2.0.0.md)
- [CI and security checks](ci.md)
- [Windows real-install test checklist](windows-test-checklist.md)
- [Microsoft Store listing draft](store-listing.md)

## Plans and decisions

- [v1 spec](plans/specs/starorg-codex-v1.md)
- [v1 addendum: dumps, LUG hooks, Smart Citizen import, StarOrg Tools sync, fleet and ships, dev mode (explorer item finder, assets, memory limit), strings grouping and owners, gamedata port, local MCP server, stale reasons, blueprint markers, quest item hints](plans/specs/starorg-codex-v1-addendum.md)
- [Model export: 3D print processing (experimental)](plans/specs/model-print.md)
- [Obtain hints: where to get it, in descriptions](plans/specs/obtain-hints.md)
- [Missing names: names for item keys stock lacks, and a raw-key guard](plans/specs/missing-names.md)
- [Live telemetry (experimental): the game's local gRPC service in the app](plans/specs/live-telemetry.md)
- [Patch repos: patches from git repositories, without an app update](plans/specs/patch-repos.md)
- [Standalone MCP: game data from the published dumps, UEX and the wikis, no install needed](plans/specs/mcp-standalone.md)
- [Flight model blocks: boost from the block the game uses](plans/specs/flight-model-blocks.md)
- [Crafting data: recipes, quality and blueprint sources in the MCP server](plans/specs/crafting-data.md)
- [Wikelo trades: what he wants, what he gives, what changed](plans/specs/wikelo-trades.md)
- [Port sc-telemetry and its local bridge into the app](plans/specs/sc-telemetry-port.md)
- [Telemetry relay: share chosen live data with a team's own relay](plans/specs/telemetry-relay.md)
- [Live telemetry page: more live info (ship, location, farm, session, long-term stats)](plans/specs/telemetry-xeon-port.md)
- [Telemetry display: a second window for the Corsair Xeneon Edge](plans/specs/telemetry-display-window.md)
- [LAN view: Live telemetry on your own phone or tablet (opt-in actions per device)](plans/specs/telemetry-lan-view.md)
- [Interactive cockpit: stateful controls, panels, layouts, windows and sharing](plans/specs/telemetry-interactive-cockpit.md)
- [Stream overlay: a local-only OBS view of Live telemetry](plans/specs/obs-overlay.md)
- [Live telemetry: refinery done, ATC place hint, missile lamp and quantum fuel checks](plans/specs/telemetry-refinery-atc.md)
- [Added in: the game version that added a blueprint or mission](plans/specs/first-seen-version.md)
- [Live telemetry: the displayinfo line and this PC's fps](plans/specs/telemetry-displayinfo.md)
- [Mission reputation: every faction a contract changes](plans/specs/mission-rep-all-factions.md)
- [Live telemetry: find the game's port and passphrase (Windows: never sees the game)](plans/specs/telemetry-port-discovery.md)
- [Settings tree, Live telemetry quick settings and the bridge's root page](plans/specs/settings-tree.md)
- [Cockpit group in the sidebar](plans/specs/cockpit-group.md)
- [Mission reputation: per-faction title tag and affinity](plans/specs/mission-rep-toggles.md)
- [Cockpit: the current ship in 3D](plans/specs/cockpit-ship-model.md)
- [Alert sounds: per-alert choice, volumes, own files and Game.log event sounds](plans/specs/alert-sounds.md)
- [Refinery orders: your work orders with a countdown, marked READY from Game.log](plans/specs/refinery-orders.md)
- [Blueprints Plan: summed materials](plans/specs/blueprint-plan-materials.md)
- [Ship maker theme: the accent and cockpit frames follow your ship's maker](plans/specs/maker-theme.md)
- [Apply when the game closes, and always apply automatically when needed](plans/specs/apply-on-game-close.md)
- [2.x: plugin framework and device integrations (draft)](plans/specs/v2-plugin-framework.md)
- [2.x plugin framework threat model](plans/specs/v2-threat-model.md)
- [2.x signals: the catalogue and the bus (P1)](plans/specs/v2-signals.md)
- [2.x plugin host: manifests, dependencies, lifecycle and grants (P2)](plans/specs/v2-plugin-host.md)
- [2.x Live telemetry as a built-in plugin (P2)](plans/specs/v2-telemetry-plugin.md)
- [2.x the telemetry bridge and the MCP server as built-in plugins (P2)](plans/specs/v2-bridge-and-mcp-plugins.md)
- [2.x devices and bindings (P3)](plans/specs/v2-devices-and-bindings.md)
- [2.x Virpil LEDs: the first device plugin (P3)](plans/specs/v2-virpil-leds.md)
- [2.1 / 2.2: hangar timers, sounds, StarOrg Tools and Lab links](plans/specs/v21-timers-sounds-links.md)
- [2.1 missions show their place and open the Lab map](plans/specs/mission-places.md)
- [2.x plugin repo structure: built-ins, third-party repos and the plugin index](plans/specs/v2-plugin-repo-structure.md)
- [2.1 overlay designer: whole stream overlays, built like cockpits](plans/specs/overlay-designer.md)
- [2.1 cockpit designs over MCP: let Claude draft and edit them](plans/specs/mcp-cockpit-designs.md)
- [2.x panel designer: user-made panels, looks and overlays](plans/specs/v2-panel-designer.md)
- [2.x content packs: user-added sounds, looks, panels and layouts](plans/specs/v2-content-packs.md)
- [Navigation and in-game overlays, with StarOrg Lab and Snares links](plans/specs/nav-game-overlay.md)
- Decisions: [Tauri + Svelte UI](decisions/tauri-svelte-ui.md) · [StarBreaker as a library](decisions/starbreaker-as-library.md) · [Own patch format](decisions/own-patch-format.md) · [Rename to starorg-codex (0.3.0)](decisions/rename-to-starorg-codex.md) · [HID library for device lights](decisions/hid-library.md)
- [Now](plans/now/todo.md) · [Next](plans/next/backlog.md) · [Later](plans/later/ideas.md)

## Repo

- [README](../README.md) · [Contributing](../CONTRIBUTING.md) · [Agent and repo guide](../AGENTS.md) · [Patches and pull requests](../PATCH.md) · [Code of Conduct](../CODE_OF_CONDUCT.md) · [Security policy](../SECURITY.md) · [License (MIT)](../LICENSE) · [Third-party notices](../THIRD_PARTY_NOTICES.md) · [Changelog](../CHANGELOG.md)
- [App (Tauri + Svelte) README](../app/README.md) · [starorg-gamedata README](../crates/starorg-gamedata/README.md)
