---
title: "Plugins from a file: install one, or make and sign your own"
tags: [docs]
updated: 2027-01-01
---

# Plugins from a file: install one, or make and sign your own

A plugin file is a `.zip` (it may also end in `.starorg`) and is signed by whoever made it: you, or somebody who gave
it to you. StarOrg never sees it, so only install one from somebody you trust. It can hold a small
WebAssembly program, for example one that connects StarOrg Codex to a server you run, and cockpit
content: themes, widgets, screens and overlay templates. Content alone needs no code.

All builds take plugins from files since 2.3, the Microsoft Store version since the release after it.

## Install one

1. **Settings > Add-ons > Plugins > Plugins from a file**: press **Install from a file** and pick the
   `.zip`. Do not unpack it.
2. Read what it asks for, pick what it may read of the game's log if it asks, and press **Install**.
   Your system asks once more. If the plugin can send what it reads of the log to the internet, a
   second question says so.
3. If its page asks for the **Address of your server**, paste a link to the server there and press
   **Save**. Only the name of the server is kept. Whoever runs it can read what the plugin sends, so
   enter only one you trust. Another address signs you out of the old one.
4. Turn on its switch. Most need Live telemetry. Some also have options of their own on their page, such as
   **Sharing**, which starts off: a plugin that has it sends nothing until you turn it on.

Is it the first plugin of this maker on this PC, the review says **New maker** and shows the
fingerprint of their key. If you can, ask the maker for theirs and compare. Your yes puts the maker on
**Makers you trust**, called by the plugin's id; a no stores nothing. Their next plugins and
updates are still reviewed, but the maker is no longer new. There is room for four makers and two
plugins.

**Remove** at a maker also uninstalls their plugins.

The plugin is called by its own name, with your name for its maker beside it. The name is the maker's
text, so the app shows "Private plugin 1" or "2" instead when it could mislead: when it reads like a part
of StarOrg Codex ("Live telemetry"), holds "StarOrg" or "Star Citizen", or has hidden or unusual signs. Spaces
do not count: "Star organiser" holds "StarOrg" too. Two plugins with one name get a (1) and a (2).

## Make one

What you need:

- this repository, with Rust and Node.js as in the [README](../README.md);
- `npm ci` in the `app` folder, once: the signing command comes with it.

The same commands work on Linux and Windows. Nothing here goes on the network, apart from what
cargo fetches for its first build.

### 1. Make a key

```sh
node scripts/private-plugin.mjs key ~/keys/my-plugins.key
```

It asks for a password twice and writes two files. (`--no-password` makes a key without one: then
whoever gets the file can sign as you.)

| File | What it is |
|---|---|
| `my-plugins.key` | The **private** key. Keep it to yourself, with a copy in a safe place. Never put it into a repository or paste it anywhere |
| `my-plugins.key.pub` | The public key. `pack` puts it into the plugin file |

Lose the private key and you cannot update what it signed: the app ties a plugin's id to the first
key that installed it. Is it stolen, remove the key in the app at once. That uninstalls what it
signed. A later file with that key is then shown with a warning that the key was on your list before.

### 2. Pack and sign

A plugin is a folder:

| File | |
|---|---|
| `plugin.toml` | The manifest: id, version and what it asks for |
| `plugin.wasm`, or `plugin.wat` | The code, or its text form. Left out when `content` is all the plugin asks for |
| `content/<kind>/<name>.json` | Cockpit content ([below](#cockpit-content)) |
| `LICENSE`, `THIRD_PARTY_NOTICES.md` | Both have to be there |
| `assets/icon.svg` | Optional |

```sh
node scripts/private-plugin.mjs pack examples/private-plugin --key ~/keys/my-plugins.key --out ~/plugins
```

It packs the folder, asks for the key's password, signs, and checks the result with the app's own
reader, limits and engine. Only a file the app would take is written: `<id>-<version>.starorg`. That
is a zip with the package (`.scplugin`), its signature (`.scplugin.sig`) and your public key (`.pub`);
it may be renamed to `.zip`. A file without the `.pub` works too, on a PC that has your key already.

To check a file again, or somebody else's:

```sh
node scripts/private-plugin.mjs check ~/plugins/com.example.logcounter-1.1.0.starorg
```

Name a `.pub` file after it to be sure that it is signed with that key. `check` prints
the key with its fingerprint, the id, the version, the hash and what the plugin asks for. It cannot
know what is on your PC: the app also refuses a version below the highest one you had, and an id that another key
installed first.

### 3. Give it to somebody

If it needs something a later StarOrg Codex added, put `min_app = "2.4.0"` under `[plugin]`: an older app then says
which version it needs.

Hand over the file, and tell people the fingerprint in another way, for example on your website:
`check` prints it, and the app shows it to them.

Adding a key by hand is only needed for a file without its `.pub`: **Makers you trust > Add a maker by
hand** takes the text of the `.pub` file and a name for it, and your system asks once more.

## The sample

`examples/private-plugin` counts what happens in the game: a ship arrives, you respawn, a zone
notice. It asks for the game's events without names, and 4 KiB to keep its number. It has no
internet access. It also brings one theme (**Ember desk**), one widget that shows its count (**Event
counter**), one screen (**Counter desk**), one overlay template (**Ember strip**) and one option of its
own (**Start at zero**). It takes [two links and has one button](#links-and-buttons).

After installing it, turn it on and look at the line under its name:

| Line | When |
|---|---|
| Off | Its option **Sharing** is off, as at first |
| Waiting | Sharing is on, and nothing has happened yet |
| Connected | It has counted something, now or before a restart |
| Game.log reading is off | Live telemetry is off, or its **Read Game.log events** is |

**Saved on this PC** on its page then shows a few bytes: the number. To see the number itself, open the
designer: its items are under **Plugin: Log counter** in the lists of parts, themes, screens and
overlays. Put **Event counter** on a page of yours, or use a copy of **Counter desk**.

## What a private plugin may ask for

| In `[capabilities]` | At most |
|---|---|
| `log` | `"events"`, or `"redacted"`: the log's lines with player names. Never the complete log |
| `net` | Two hosts. One where anybody can have a place needs a path of its own |
| `user_server` | One server whose address the user enters ([below](#a-server-the-user-enters)). It counts as one of the two hosts |
| `sign_in`, `secrets = ["token"]` | A sign-in at one of those hosts, started by your press of Connect |
| `storage` | 1 MiB of small values |
| `data` | A database of up to 10 GiB; it starts with 50 MiB until you allow more |
| `values` | 32 live values of its own, shown in widgets on this PC |
| `content` | Any of `"looks"`, `"panels"`, `"mfds"`, `"overlays"`: 24 documents, 256 KiB each and 2 MiB together |
| `links`, `opens` | 8 links that websites and programs can open, and 8 buttons on its page ([below](#links-and-buttons)) |

Besides these it may have up to 8 [options of its own](#options-of-its-own).

`kind` is `["sink"]`, and `[depends]` may name Live telemetry (`tools.starorg.telemetry`) alone. The
code may have 1 MiB and use 16 MiB of memory, and it may send 16 MiB a day. Anything else is refused
when you pack it. The id is yours to choose, but not one that begins with `tools.starorg.`.

A plugin with a sign-in names where it signs in:

```toml
[capabilities]
log     = "redacted"
net     = ["api.example.org"]
sign_in = true
secrets = ["token"]
storage = "64KiB"

[sign_in]
host       = "api.example.org"     # one of `net`
login      = "/auth/login"         # opened in the browser
token      = "/auth/token"         # turns the code into a sign-in
callback   = "/api/demo/callback"  # the way back on this PC; left out: "/cb"
token_body = "form"                # or "json"
```

### A server the user enters

If everybody who uses your plugin has a server of their own, do not name a host. Since 2.4 the user can
enter it:

```toml
[plugin]
# id, name, version and so on
min_app = "2.4.0"

[capabilities]
log         = "redacted"
user_server = true             # needs `sign_in = true`
sign_in     = true
secrets     = ["token"]

[sign_in]                      # without `host`
login      = "/auth/login"
token      = "/auth/token"
callback   = "/api/demo/callback"
token_body = "form"
```

- In `net_request` use the host `user-server.invalid`. The app sends the request to the address
  the user entered. Do not put this name into `net`.
- Hosts in `net` still work beside it: one, since the user's server counts as the other.
- Your plugin is not told the address. Until there is one, its requests to `user-server.invalid` fail with
  `refused`, and Connect is off. After a change it starts again, without the old sign-in.
- The server needs a public name and HTTPS on port 443. IP addresses, other ports and names of a home
  network are refused.

## Cockpit content

| Folder | Holds | The file is what you get from |
|---|---|---|
| `content/looks/` | Themes | **Share** of a theme |
| `content/panels/` | Widgets | **Share** of a panel |
| `content/mfds/` | Screens (whole cockpits) | **Share** of a screen design |
| `content/overlays/` | Overlay templates | **Share** of an overlay |

So: make it in the designer, share it to a file, and put that file into the folder. A name has `a-z`,
`0-9` and `-`. `content` in the manifest lists exactly the folders that are there. A screen or an
overlay carries its own widgets and theme inside its file, as the share does.

- It is data. The app draws it; there is no code, script, web address, picture or font in it.
- It is read like a file somebody shared with you: **dangerous actions are taken out**, a whole press
  or button at a time, and the review lists every button and what it really does before you install,
  also those of the app's own panels in it.
- It shows in the designer's lists while the plugin is on. A screen can be opened as it is or
  duplicated; an overlay template is only used as a copy, and is never on a stream or over the game by
  itself. A copy is yours: no update of the plugin changes it.
- Turn the plugin off or uninstall it, and a design of yours that uses one of its widgets or themes
  keeps its place and says what is missing. It is back when the plugin is, also after a reinstall
  and in the other of the two places.

## Live values

A plugin can show numbers and words it worked out itself. Declare each, and put the count into
`values`:

```toml
[capabilities]
values = 2

[values.queue]
kind = "number"      # "bool", "number", "count", "state" or "text"
unit = "s"
min = 0
max = 3600
stale_after = 60     # seconds, 1 to 86400; left out: a value counts until the next one

[values.mode]
kind = "state"
keys = ["IDLE", "BUSY"]
```

In a widget, write `"plugin.self.queue"` where a signal's name goes. The app puts the plugin's real
name there when it reads the file. A file that names a value you did not declare, or another plugin's,
is refused: by `check` and `pack`, and by the app. The code sets values with
`{"t":"value_set","values":[{"name":"queue","v":12}]}`.

When there is nothing to show, the widget says why, and never shows 0 or the last number instead:

| It says | When |
|---|---|
| Plugin is off | The plugin is off, stopped or held |
| Value is too old | Older than `stale_after` |
| No data from the plugin | It runs and has not set the value |
| Plugin not installed | It is not on this PC, or no longer has this value |
| Not shown here | On a stream, over the game, on a phone or tablet: a plugin's values are shown in the app's own windows on this PC only |

A text value has at most 48 characters, without hidden ones, and is drawn as text only. A value
cannot switch a page, hide a part or play a sound.

## Options of its own

```toml
[settings.from_zero]
type = "bool"
label = "Start at zero"
help = "Off: it goes on from the number it had."
default = false
```

At most 8, on/off only, and always off at first. A label and a help text have the same signs as a
[link's label](#links-and-buttons). They are on the plugin's page under **Sharing**, marked
as the plugin's own words. The code gets them in `start` (`"options":{"sharing":false,"from_zero":true}`);
changing one starts the plugin anew. A plugin without code cannot have any. An option is kept over
updates while its label and help stay as they are. A new one, or one with other words, is off after the
update, and the review says so. They are taken away with the plugin.

## Links and buttons

A plugin can take links, for example from a page of your server. The sample takes this one, which
adds 5 to its count:

```text
starorg-codex://plugin/com.example.logcounter/add?count=5
```

The id is the one in your `plugin.toml`. Each link is declared, with what it may carry:

```toml
[capabilities]
links = true
opens = true

[links.show]
label      = "Show the counter"   # the words you see, in quotes
opens_page = true                 # only shows the plugin's page

[links.add]
label = "Add to the count"
[links.add.params.count]
type     = "number"               # or "text" (max_length), "bool", "choice" (choices)
min      = 1
max      = 99
required = true

[opens.mining]
label  = "Where to mine"
screen = "mining"                 # or: url = "https://docs.example.org/notes"
```

- StarOrg Codex asks you before the plugin gets anything, and shows every value, in the order your
  `plugin.toml` has them. A link that does not fit its declaration is ignored. After your yes
  the plugin gets the event `link` with the name and the values, not the link itself.
- The plugin must be on. A link never turns it on, installs or signs in anything.
- **Always allow this link** is there only with `opens_page = true`; the plugin does not hear of
  those. An update asks again. **Ask me again** on the plugin's page takes it back.
- **Links** on the plugin's page lists them, with **Copy example link**, and has the buttons of
  `[opens]`. Only your press opens one. The address is fixed: no port, `?` or `#` in it.

In a link, write a space as `%20` and encode everything that is not a letter or digit. The names
are in small letters. Six links a minute and 15 in ten minutes are looked at, and one question waits
at a time.

A label has letters and digits of any script, spaces, and `. , ' ( ) - / & : ! ? + %`. A plugin of
cockpit content only, without code, can have buttons, but no links, live values or options.

## What the code looks like

The module imports nothing. It exports its `memory` and three functions:

| Export | |
|---|---|
| `so_alloc(len) -> ptr` | Room for an event |
| `so_free(ptr, len)` | That room is free again |
| `so_event(head, head_len, body, body_len) -> i64` | One event, as JSON. The answer is a list of actions, as JSON: its place in the upper 32 bits, its length in the lower. 0 is an empty list |

The first event is always `start`; it has your options (`"options":{"sharing":true}`), and with
`log` whether the game runs. The sample's [`plugin.wat`](../examples/private-plugin/plugin.wat) is a
whole plugin with comments. Every event and action, and all limits, are in the
[specification](plans/specs/plugin-sandbox.md): section 4 for the interface, 22.4 for the services,
22.15 for private plugins and 22.16 for links.

## Updating

Raise `version` in `plugin.toml`, pack it with the same key, and press **Update from a file** on the
plugin's page. You see what is new before you say yes, item by item for its content. Templates change
with the update; the copies you made of them do not. A lower version is refused, also after an
uninstall. The same version with other content is taken, and the review says so.
