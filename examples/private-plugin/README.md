# Sample private plugin

Counts what happens in the game, keeps the number on this PC and shows it in a widget. No internet
access, no names. It takes two links and has one button, to try them out.

| | |
|---|---|
| `plugin.toml` | What it asks for, its live value, its option, its links and its button |
| `content/looks/ember-desk.json` | A theme |
| `content/panels/event-counter.json` | A widget with the count, `plugin.self.events` |
| `content/mfds/counter-desk.json` | A screen template, with its own copy of both |
| `content/overlays/ember-strip.json` | An overlay template. On a stream a plugin's value reads "Not shown here", so this one shows the game's signals |

`plugin.wat` is the whole code, with comments. How to sign it with a key of your own and install it:
[Private plugins](../../docs/private-plugins.md).
