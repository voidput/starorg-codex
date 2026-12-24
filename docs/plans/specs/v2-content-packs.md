---
title: "2.x content packs: user-added sounds, looks, panels and layouts"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-23
---

# 2.x content packs: user-added sounds, looks, panels and layouts

Owner ask (2026-12-23): "lets work on it in 2.0 of the app along with the plugins and addons
for user added sounds themes etc".

Umbrella: [v2-plugin-framework.md](v2-plugin-framework.md). What goes in a pack:
[v2-panel-designer.md](v2-panel-designer.md) (panels, looks, MFDs) and `alert-sounds.md`
(sounds). Where code plugins live: [v2-plugin-repo-structure.md](v2-plugin-repo-structure.md).

## 1. The split: plugin or pack

| | Plugin | Pack |
|---|---|---|
| Holds | code (built-in Rust, a loopback client, later WebAssembly) | data only |
| Can | read signals, drive devices, raise input events, within its grants | be shown or played by the app |
| Needs | a manifest, capabilities, grants, the broker, an audit trail | a manifest and validation |
| Risk | what its grants allow | a misleading label, an oversized or malformed file |
| Ships in | 2.0 for built-ins, 2.2 for third parties (umbrella P5) | 2.0 |

A pack has **no capabilities**. It cannot read a signal, reach the network, touch a device or
press an action by itself. Everything in it is drawn or played by app code that already
exists, after the app's own checks. That is why packs can ship long before the sandbox, and why
"add-on" in the UI can mean a pack for most users.

A plugin may **carry** pack content (a device plugin with a matching panel). The content is
checked as a pack; the plugin gains nothing by it.

## 2. What a pack can hold (version 1)

| Kind | Content | Checked by |
|---|---|---|
| `sounds` | alert tones or spoken callouts, by alert id | the sound library's decoder and limits (`alert-sounds.md`) |
| `look` | one or more looks | the look validator and contrast check (designer 5.2) |
| `panel` | one or more custom panels | the panel validator (designer 3) |
| `mfd` | layouts with the panels and looks they use | the layout import rules (cockpit 8.2) |
| `bars` | quick-action bars | the same rules; dangerous actions stripped unless kept |

Reserved, not in version 1: `icons`, `bindings` (device binding sets, devices spec), `voices`
beyond fixed files. A pack with a kind this build does not know installs the kinds it does and
names the rest.

Never in a pack: code, markup, URLs, fonts, images other than the pack's own icon, anything
with `identity.*` values, settings, grants, switches.

## 3. Format

A pack is a folder, or the same folder zipped as `<id>.codexpack`.

```text
my-pack/
  pack.json
  icon.png            optional, 256x256 at most, shown in the list only
  LICENSE             optional, plain text
  sounds/<alert_id>.<wav|ogg|mp3|flac>
  looks/<name>.json
  panels/<name>.json
  mfds/<name>.json
```

```json
{
  "format": "starorg-codex-pack",
  "version": 1,
  "id": "example.night-flight",
  "name": "Night flight",
  "pack_version": "1.0.0",
  "author": "Example",
  "license": "CC-BY-4.0",
  "about": "A dim red look and matching tones.",
  "kinds": ["look", "sounds"],
  "sounds": { "kind": "tones" },
  "needs_app": "2.0.0"
}
```

- `pack.json` is a superset of the sound pack file already agreed with the Edge tiles
  (`name`, `author`, `kind` of `voice` or `tones`): a folder holding only that older file and
  sound files is read as a `sounds` pack, so existing packs keep working. **Verify** against
  the shipped loader before building.
- `id`: lower case, `a-z 0-9 . -`, 3 to 64 characters. `author` and `license` are required to
  share a pack through a repository and optional for a local folder.
- Limits: zip 32 MB, unpacked 64 MB, 256 files, one file 8 MB (sounds) or 256 KB (JSON), no
  nesting beyond the folders above, no other file names, no encryption, no links, paths
  checked against traversal. Anything else: the whole pack is refused with the reason.
- Sound files are decoded by the app's own decoder before they are accepted; a file that does
  not decode, or runs past the length limit, is dropped and named.

## 4. On disk

Beside `plugins/` and `patch-repos/` in the app's data folder:

```text
<data>/
  packs/
    installed.json           id, version, sha256, origin, kinds switched on
    <id>/<version>/          unpacked, read-only after unpack
    dev/<id>/                a folder dropped in by hand; watched while the Packs page is open
```

- Nothing is written to the game install.
- `dev/` is for making packs: an edited look or panel shows within a couple of seconds, with
  validation errors listed against the file and line. Marked "local" in the list.
- Removing a pack removes its folder. Things made **from** it (a duplicated look, an edited
  panel) belong to the user and stay. Layouts that still point at a removed item say so and
  fall back to the default look or an empty tile.

## 5. In the app

**Settings > Add-ons** (section 10, decision 1; this settles umbrella open decision 8), two lists: **Plugins** (the host's
list) and **Packs**.

- **Add from a file** (open dialog, Rust reads at most the size cap), **Add from a folder**,
  or a pasted share code for a single panel, look or MFD (cockpit 8.1).
- **Preview before install:** name, author, licence, each item it adds, sounds with a Play
  button, looks with a swatch row and contrast marks, panels with a render on sample data,
  every action button as "label: real action name", and what will be skipped and why.
- After install each kind has its own switch. Installing turns nothing on by itself: a sound
  pack is offered in the alert sound pickers, a look in the look picker, a panel in the
  catalogue. Nothing in use changes until the user picks it.
- **Export pack:** pick looks, panels, MFDs and own sounds, fill in name, author and licence,
  save a `.codexpack`. Built by allowlist, as layout export is: no handle, path, device name,
  token or session data can be in it. Sounds the user did not make are their responsibility;
  the dialog says so.

## 6. Finding packs

2.0: files and folders only.

After 2.0, one of (umbrella open decision 4): pack repositories on the patch-repo model, with
the same consent rule (nothing is fetched until the user adds a source and allows download),
the same pinning and the same review-before-update. A pack index entry needs only id, version,
SHA-256, size and kinds, because a pack asks for no capabilities. No accounts, ratings or
payment.

## 7. Security and privacy

- All pack content is untrusted input. Each kind goes through the validator its own spec
  defines; this spec adds only the container checks (section 3).
- A pack is never executed and never fetched from. Rendering a pack makes no request.
- Text from a pack (names, labels, about) is plain text, capped, with control and
  direction-override characters removed.
- Installing or enabling a pack never changes a gate: game actions, LAN view, the bridge, the
  relay, the overlay, any plugin grant.
- The diagnostics report lists pack ids, versions and kinds; no content.
- Threat model: add a row for packs (container tricks, decoder bugs, misleading labels,
  licence of shared sounds) when this spec is agreed.

## 8. Phases

| Phase | Ships | Needs | Target |
|---|---|---|---|
| K1 | Container, validator, `packs/`, Add-ons page with Packs list; `sounds` kind, old sound packs read as packs | alert sounds | 2.0 |
| K2 | `look` and `panel` kinds, preview renders, `dev/` watch | designer D1, D3 | 2.0 |
| K3 | `mfd` and `bars` kinds, Export pack | designer D4, cockpit 4 | 2.0 or 2.1 |
| K4 | Pack repositories | umbrella P5 decisions | 2.2 |

## 9. Tests and gates

- Container: oversize, zip bomb, traversal names, links, extra files, nested zips, wrong
  format or version, newer version, duplicate ids.
- Old sound pack folder reads as a `sounds` pack with the same result as today.
- Export of a state seeded with secrets finds none of them (cockpit stage 4 list).
- Install changes no setting outside `packs/installed.json`; a test compares settings before
  and after.
- Remove leaves user-made copies and marks dangling references.

## 10. Decisions

Owner, 2026-12-23: no preference between the options, "as long as it hits a usecase". Each
question takes the recommended option. Any of them can be reopened.

| # | Decided | Use case it serves |
|---|---|---|
| 1 | The page is **Add-ons**, with **Plugins** and **Packs** inside | one place to see everything added to the app, with the risky kind kept apart |
| 2 | Extension `.codexpack` | a file a friend can be sent and double-check by name |
| 3 | The app re-licenses nothing. Our own packs ship with a licence file; a user's export is the user's responsibility and the dialog says so | sharing a pack without the app making a promise about someone else's audio |
| 4 | K1 (sound packs in the new container) ships first, alone | user-added sounds work in 2.0 even if the designer slips |

Still the owner's call, because it is about rights and not design: whether packs built from
the paid voice plan's output may be re-shared by users. Until answered, the Export dialog
leaves voice-plan callouts unticked by default.
