---
title: Stopped plugins
tags: [docs]
updated: 2026-12-30
---

# Stopped plugins

StarOrg Codex can carry plugins that you install yourself, such as the Telemetry relay. StarOrg can
stop such a plugin, or some versions of it, on every PC that has it. This page says when that
happens, what it does and what you can do.

## Stopped now

Nothing is stopped now.

## Why a plugin is stopped

The app shows one of these lines. The words are part of the app; the list it reads only says which
one.

| Line in the app | Meaning |
|---|---|
| Stopped by StarOrg: a security problem was found in this version. | Running it could harm you or others. |
| Stopped by StarOrg: this version breaks the game's or a service's terms. | It may not be used as it is. |
| Stopped by StarOrg: this version does not work as it should. | A fault that is worse than not having it. |
| Stopped by StarOrg: this version was withdrawn. | It should not have been published. |
| Stopped by StarOrg: this version is stopped for now. | Any other reason, or one your app does not know yet. |

## What a stop does

- The plugin ends at once and does not start again. For the Telemetry relay, sharing and See my team
  end with it, and stay off when the stop is lifted, until you start them again.
- Nothing is deleted. The plugin's files, settings and sign-in stay until you remove them.
- There is no switch that gets round it.

## What you can do

- **Update**, when the row in Settings > Add-ons > Plugins offers a newer version that is not stopped.
- **Remove** the plugin. You choose whether what it saved on this PC stays.
- **Remove saved relay sign-in** (Telemetry relay only) deletes the sign-in and the room password or
  invite. It works while the plugin is stopped, and also when it was never installed.

## How the app finds out

While a plugin that can send data off your PC is installed, the app reads the official list from
GitHub at each start and every 6 hours. This goes with the plugin and has no switch of its own;
"Check for updates" does not change it. GitHub sees your IP address and the app's name and version.
Nothing about you or your plugins is sent. Without such a plugin the list is not read, apart from
when you press Install.

If the list could not be read for 7 days, a plugin that can send waits until it has been read once:
"waiting for the stop list: connect to the internet once".
