---
title: "Global keys"
tags: [docs, plans, specs]
status: active
updated: 2026-12-30
---

# Global keys

Owner ask (2026-12-30): keys that work in the game, to toggle the overlay, open the overlay editor
and, later, read the screen ([screen reader](screen-reader.md)). On Windows and Linux.

## Rules

1. **Off by default**, one switch (`config.toml` `[hotkeys] enabled`).
2. **A closed list of the app's own actions** (`crate::hotkeys::Action`). None presses a key, sends
   anything to the game, or turns a feature on. A game action can never be bound here.
3. **No key is listened to.** The system hands over the chosen keys only. No keyboard hook, no
   `/dev/input`, nothing logged.
4. A key needs Ctrl, Alt or Super, but for F13 to F24, Pause and Scroll Lock: alone it would be
   taken from the game and from typing.
5. Only the main window can change the keys: no link, LAN device, bridge or MCP tool can.

## Actions

| Id | Default | Does |
|---|---|---|
| `overlay-toggle` | Ctrl+Alt+O | what `--overlay toggle` does |
| `overlay-build` | Ctrl+Alt+B | Build on screen on the chosen overlay; again: ends it, the draft is kept |
| `overlay-editor` | Ctrl+Alt+E | the app to the front, the editor open on the chosen overlay |

Ids are in the settings and in the desktop's own list: never rename one. `overlay-toggle` is done by
the host. The other two go to the main window as the event `hotkey`, because it has the designs.

## Who holds the keys

| System | Way | Where the player changes a key |
|---|---|---|
| Windows | `RegisterHotKey` (`tauri-plugin-global-shortcut`) | on the card |
| Linux, X11 | `XGrabKey` (same plugin) | on the card |
| Linux, Wayland | portal `org.freedesktop.portal.GlobalShortcuts` over the `dbus` crate | in the desktop's window |
| Wayland without that portal | none | the `--overlay` command and a desktop shortcut |

The session decides (`WAYLAND_DISPLAY`), not the window's backend: under XWayland a grab sees only
the keys of X windows.

### The portal

- It serves only a program it can name. Asked without a name it answers `NotAllowed: An app id is
  required` (seen 2026-12-30, xdg-desktop-portal 1.22.2). `org.freedesktop.host.portal.Registry`
  gives the connection a name when a `.desktop` file with that id exists. The app tries its known
  names; an AppImage has `starorg-codex-app-handler`, written for the links.
- The keys on the card are suggestions for the first time. The desktop asks the player, keeps the
  answer and does not ask again. **No** in that window turns the switch off, or every start would ask.
- One thread and one private connection for each start. Stop closes the session and waits for the thread.

## Checked, and not

- Tests: the key names against the plugin's parser, repeats and late events, the settings, and the
  portal's whole exchange against a made-up portal on a private bus.
- **Not checked by hand:** a real press on KDE with the game in front, X11, GNOME, any Windows PC.
- Build on screen from the game: the game may keep the mouse while it steers. Then open a game screen
  with a free pointer first. To be tried.

## Later

- `screen-read`, with the [screen reader](screen-reader.md).
- Actions of plugins, as `plugin.<id>.<action>`: the player gives each a key; a plugin never picks or
  changes one, and hears only that its action ran. Needs its own rule in the
  [threat model](v2-threat-model.md).
