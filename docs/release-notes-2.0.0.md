---
title: Release notes 2.0.0 (draft)
tags: [docs]
updated: 2026-12-24
---

# Release notes 2.0.0 (draft)

The text for the top of the 2.0.0 release and its changelog entry, above the list release-please
makes. The app shows the first 40 lines of a release under **What's new** as plain text, so keep it
short and free of tables. How to put it in place: [release](release.md#release-notes-by-hand).

Every line describes the finished 2.0.0. Check the list at the end against the final build first.

<!-- notes start -->

## StarOrg Codex 2.0

Your settings, blueprints, ships and backups stay as they are. Nothing new is switched on.

### New

- Plugins: Live telemetry, the telemetry bridge, the telemetry relay, Joystick slots and the local MCP server each have one switch and a page of their own under Settings > Add-ons > Plugins. What is off leaves the rest of the app.
- Ready-made screens: Full dashboard (it follows what you do), Pocket for a phone, Flight, Landing, Combat, Gunner, Quantum, Ship systems, Ground vehicle, Mining, Missions, Controls pad, On foot, and Session and server. Open one as it is, or duplicate it and change it.
- Cockpits: one page to open a cockpit in a window of its own, in this window or on a paired phone. Up to three displays, each with its own. A display set opens them all on their monitors in one click, and sets the cockpit of your paired phones and tablets.
- Themes: dress a whole cockpit in one of ten themes, most with several colours, from Cockpits, for each display or on a phone. Every ready-made cockpit now comes in one that suits it.
- Looks for 17 ship makers: a screen can take the colours of the ship you fly.
- Designer: make your own panels and screens from live values, with your own colours and rules, for a second monitor, a tablet or a touch strip. Show a screen in the app or on a display, or use a panel as an OBS overlay.
- Screens on a phone or tablet: a device you paired over LAN view can show the ready-made screens and your own in its browser. Devices paired before 2.0 need Screens on this device turned on; keys press only while Allow actions is on. Each device has a cockpit screen of its own: pick it on the device, or for it on the PC.
- To build with: rings and bars, a dial, jump steps, progress, a chart, a banner, a clock and a view of your ship; buttons that show their state, on/off switches, a mode selector, a stepper and page buttons; and templates to start from.
- Packs: add sounds, looks, panels and whole screens from a file you got from someone, and make a pack of your own. A pack is data only: nothing in it runs.
- Telemetry relay: share the live data you choose with a relay your team runs. Off until you turn the plugin on, set it up and start sharing.
- Stream overlay: Add to OBS makes the Browser Source for you, and the overlay can play your alert sounds.
- Game.log events: panels, alert sounds and overlays can react to what the game writes to its log, such as a contract done or a blueprint received. You can watch for up to eight texts of your own.
- Joystick slots (experimental, off): shows which stick the game has in which slot, and what to do when they moved. It only reads; it never changes your binds.
- Mining: type the number your scanner shows over a rock and see which rocks it can be, how many, and what they can hold.
- Guns by name: the cockpit and the Combat and Gunner screens list your guns, each ready, not ready or off.
- Helmet key: where the last reading says the air is not breathable, it warns you and asks before it presses.
- Local MCP server: many wrong answers are fixed. You can ask for a ship by its name and where to buy one, and ask about contracts and what they need, reputation, crafted stats, plants and travel.
- Alerts in words: the display, a phone's cockpit screen and Cockpit view in full window name an alert when it fires, for a few seconds.
- Two new alerts: Pull up (sinking fast close to the ground with the gear up; not yet tried in flight) and High heart rate (off until you turn it on).
- Hold to switch off: on cockpit screens, turning off shields, weapons or G-safe, and opening or unlocking doors, takes a 0.6 second hold.
- Full dashboard and Pocket show peak G and the coupled, G-safe and ESP state while you fly.
- Blueprints: a note says that some you own may be missing, because the app finds them in the game's logs and old logs can be gone. Open such a blueprint and press "I own this" to add it by hand, so its contracts get [Owned].
- WHERE TO GET lines on about 125 more armour and clothing items. Home asks to re-apply once for this.

### Where things moved

- The sidebar has a Cockpit group: Live telemetry, Sharing (programs on this PC, team relay, phone or tablet), Stream overlay and Cockpits (with the Designer). With Live telemetry off it is one entry.
- The telemetry display is a cockpit display now: Open telemetry display is Open cockpit. It opens Full dashboard once, and says so if you used the display before; the pages it had are Classic pages, last in the menu beside the button. What you pick after that stays. Its monitor, mode and the rest are in Cockpits > Display settings.
- The local MCP server moved from Settings > Advanced to Settings > Add-ons > Plugins.
- Live telemetry's settings moved to its page under Plugins. LAN view has its own place in Settings. The stream overlay for OBS has its own page in the sidebar.
- A HOTFIX channel with the same version as LIVE is hidden. Show older channels in Settings > Game brings it back.

### Good to know

- Sharing with a relay is off after the update, also if a 1.x build of yours had it on. The app asks once whether to start it again. Your sign-in, password and choices are kept.
- Whoever runs the relay and everyone in the room can read what you share, your Discord user id and the name the relay shows. Other players' names, your wallet and ids are never sent.
- Going back to 1.x works. Panels, screens and packs stay on disk and show again in 2.0.
- Voice packs, alerts and everything you set in Live telemetry are kept.

<!-- notes end -->

## To check against the final build

- A 1.x profile that used the telemetry display: Open cockpit opens Full dashboard and says so once;
  after Classic pages on the display it stays on those.
- The 14 ready-made screens, by these names, on Cockpit > Cockpits; Full dashboard changes page by
  itself; Pocket fits a phone over LAN view.
- 17 makers' looks, and a screen that follows the ship.
- Every element named under "To build with" is in the Designer's list, and templates are offered.
- A pack with a whole screen in it opens under Cockpits.
- MCP (`--online`): `uex_marketplace` answers what players ask for an item on UEX's marketplace, such as Pure Carinite.
- MCP: `ship` questions by plain name, and where to buy one.

## Checked against the code

- Virpil lights are left out on purpose: the released build has no device support
  ([release](release.md#profile-compatibility-across-versions)).
- Packs come from a file or folder. There is no list of packs to browse in the app.
- No setting is migrated and no key is renamed; the one change on update is that relay sharing
  stops ([telemetry relay](https://github.com/voidput/starorg-codex/blob/v2.0.0/docs/plans/specs/telemetry-relay.md)).
