---
title: "Private plugins: make a key, sign and install your own"
tags: [docs]
updated: 2026-12-30
---

# Private plugins: make a key, sign and install your own

A private plugin is a small WebAssembly program that you sign with a key of your own and install on
your own PC. StarOrg never sees it. Use it, for example, to connect StarOrg Codex to a server you
run.

**Not in any released build yet.** Private plugins are behind the cargo feature `sandbox`. Without
it the page has no such part, and the Microsoft Store version never takes them.

What you need:

- this repository, with Rust and Node.js as in the [README](../README.md);
- `npm ci` in the `app` folder, once: the signing command comes with it;
- the app built with `--features sandbox`.

The same commands work on Linux and Windows. Nothing here goes on the network, apart from what
cargo fetches for its first build.

## 1. Make a key

```sh
node scripts/private-plugin.mjs key ~/keys/my-plugins.key
```

It asks for a password twice and writes two files. (`--no-password` makes a key without one: then
whoever gets the file can sign as you.)

| File | What it is |
|---|---|
| `my-plugins.key` | The **private** key. Keep it to yourself, with a copy in a safe place. Never put it into a repository or paste it anywhere |
| `my-plugins.key.pub` | The public key. Its text goes into the app |

Lose the private key and you cannot update what it signed: the app ties a plugin's id to the first
key that installed it. Is it stolen, remove the key in the app at once. That uninstalls what it
signed.

## 2. Pack and sign

A plugin is a folder:

| File | |
|---|---|
| `plugin.toml` | The manifest: id, version and what it asks for |
| `plugin.wasm`, or `plugin.wat` | The code, or its text form |
| `LICENSE`, `THIRD_PARTY_NOTICES.md` | Both have to be there |
| `assets/icon.svg` | Optional |

```sh
node scripts/private-plugin.mjs pack examples/private-plugin --key ~/keys/my-plugins.key --out ~/plugins
```

It packs the folder, asks for the key's password, signs, and checks the result with the app's own
reader, limits and engine. Only a file the app would take is written: `<id>-<version>.zip`, holding
the package (`.scplugin`) and its signature (`.scplugin.sig`).

To check a zip again, or somebody else's:

```sh
node scripts/private-plugin.mjs check ~/plugins/com.example.logcounter-1.0.0.zip ~/keys/my-plugins.key.pub
```

It prints the key with its fingerprint, the id, the version, the hash and what the plugin asks for. It cannot know what is on your
PC: the app also refuses a version below the highest one you had, and an id that another key
installed first.

## 3. Install it

1. **Settings > Add-ons > Plugins**: turn on **Developer tools**.
2. Under **Private plugins** press **Add a key**, give it a name, and paste the text of the `.pub`
   file. Your system asks once more and shows the key's fingerprint, the same that `check` prints.
3. Press **Install from a file** and pick the zip. Read what it asks for, pick what it may read of
   the game's log, and press **Install**. Your system asks again.
4. Turn on its switch. It needs Live telemetry.

## The sample

`examples/private-plugin` counts what happens in the game: a ship arrives, you respawn, a zone
notice. It asks for the game's events without names, and 4 KiB to keep its number. It has no
internet access.

After installing it, turn it on and look at the line under its name:

| Line | When |
|---|---|
| Off | Its option **Sharing** is off, as at first |
| Waiting | Sharing is on, and nothing has happened yet |
| Connected | It has counted something, now or before a restart |
| Game.log reading is off | Live telemetry does not read the log |

**Saved on this PC** on its page then shows a few bytes: the number. The number itself is not shown,
because a private plugin cannot bring cockpit panels or live values.

## What a private plugin may ask for

| In `[capabilities]` | At most |
|---|---|
| `log` | `"events"`, or `"redacted"`: the log's lines with player names. Never the complete log |
| `net` | Two hosts. One where anybody can have a place needs a path of its own |
| `sign_in`, `secrets = ["token"]` | A sign-in at one of those hosts, started by your press of Connect |
| `storage` | 1 MiB of small values |
| `data` | A database of up to 10 GiB; it starts with 50 MiB until you allow more |
| `links`, `opens` | 8 links that websites and programs can open, and 8 buttons on its page ([below](#links-and-buttons)) |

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
  `plugin.toml` has them. A link that does
  not fit its declaration is ignored. After your yes the plugin gets the event `link` with the name
  and the values, not the link itself.
- The plugin must be on. A link never turns it on, installs or signs in anything.
- **Always allow this link** is there only with `opens_page = true`; the plugin does not hear of
  those. An update asks again. **Ask me again** on the plugin's page takes it back.
- **Links** on the plugin's page lists them, with **Copy example link**, and has the buttons of
  `[opens]`. Only your press opens one. The address is fixed: no port, `?` or `#` in it.

In a link, write a space as `%20` and encode everything that is not a letter or digit. The names
are in small letters. Six links a minute and 15 in ten minutes are looked at, and one question waits
at a time.

A label has letters and digits of any script, spaces, and `. , ' ( ) - / & : ! ? + %`. A plugin of
cockpit content only, without code, can have buttons, but no links.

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
plugin's page. You see what is new before you say yes. A lower version is refused, also after an
uninstall. The same version with other content is taken, and the review says so.
