---
title: "2.x content packs: user-added sounds, looks, panels and layouts"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-25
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
checked as a pack; the plugin gains nothing by it. **Designed on 2026-12-29** for sandboxed
plugins ([plugin sandbox](plugin-sandbox.md) 22.10): looks, panels and layouts under
`content/` in the signed package, handed to the designer through `packs_documents` under the
plugin's compiled-in name. Not sounds, overlays or bars yet.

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
  sounds/<alert_id>.<wav|ogg|mp3>    (a .flac is skipped and named)
  looks/<name>.json
  panels/<name>.json
  mfds/<name>.json
  overlays/<name>.json               (2.2, kind `overlay`; see overlay-designer)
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
  not decode, or runs past the length limit, is dropped and named. Formats: WAV, Ogg (Vorbis or
  Opus) and MP3, the own-sound check's (corrected 2026-12-23: FLAC was listed here, but the
  sound library does not read it and adding it is not worth a new parser in 2.0; a `.flac` file
  is skipped with that reason, the rest of the pack installs).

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
- Threat model: T17 and rule R35 in [v2-threat-model.md](v2-threat-model.md) (container
  tricks, decoder bugs, misleading labels, licence of shared sounds).

## 8. Phases

| Phase | Ships | Needs | Target |
|---|---|---|---|
| K1 | Container, validator, `packs/`, Add-ons page with Packs list; `sounds` kind, old sound packs read as packs | alert sounds | 2.0 |
| K2 | `look` and `panel` kinds, preview renders, `dev/` watch | designer D1, D3 | 2.0 |
| K3 | `mfd` and `bars` kinds, Export pack | designer D4, cockpit 4 | 2.0 or 2.1 |
| K4 | Pack repositories | umbrella P5 decisions | 2.2 |

### Built so far

K1 and the container side of K2 are built (branch `feat/v2-packs`, 2026-12-23). User-facing
note: [content-packs](../../content-packs.md).

- **Where.** A module of the app crate, `app/src-tauri/src/packs/` (no new workspace crate):
  `archive` (the container checks behind one `ArchiveReader` trait, a zip reader, a folder
  reader, and a fake in the tests), `manifest`, `read`, `store`, `export`, `text`. Contract:
  `app/src-tauri/src/contract/packs.rs` (real `real/packs.rs`, mock `mock_packs.rs`), mirrored
  in `app/src/lib/contract/packs.ts`. UI: Settings > **Add-ons** (`AddonsCategory.svelte`) with
  `settings/packs/PacksSection.svelte` and `PackExportCard.svelte`, view model `lib/packs.ts`.
- **Archive crate.** `.codexpack` is read and written with `zip` 9 (deflate, zlib-rs), the
  crate `starorg-data` already links: no new crate in `Cargo.lock`, no licence change. The CLI
  and the MCP server carry none of it (a test greps them for the commands).
- **Limits as section 3**, plus: an entry over 1 MB may not be compressed more than 100 to 1;
  every read stops one byte past what may still be read, so a lying size is caught; no device
  or pipe; no entry twice (case folded); no archive inside (zip, gzip, 7z, rar, xz, zstd and
  bzip2 by their first bytes); `LICENSE` at most 64 KB, the icon a PNG of at most 256 x 256 by
  its header (kept, not shown yet).
- **Ids and versions are folder names**, so they are checked harder than the format says: a
  pack id starts and ends with a letter or digit, has no `..` and is no Windows device name;
  `pack_version` is `A-Z a-z 0-9 . + -`, 1 to 32, the same ends rule. No other pack text is
  ever part of a path: stored files are named from checked alert ids and file names only.
- **Sounds** go through `sound_library::check` (the own-sound check): WAV, Ogg or MP3 by
  content, 2 MB and 10 s each. FLAC is skipped with that reason (section 3, corrected), as is
  an alert id this build does not have (rule ids and Game.log event kinds). Two sounds for one
  alert refuse the pack. The window plays a pack sound through the own-file decode path
  (`playPackSound` in `alertSound.ts`), keyed by its SHA-256.
- **Older sound packs.** A `pack.json` without `format` reads as a sounds pack named by its
  folder (voice pack id rule), with `LINES.md` and `<alert>.<ext>` beside it. A test reads every
  bundled voice pack folder and gets exactly its `index.json` entry.
- **Looks and panels** are UTF-8 JSON holding one object, at most 256 KB, kept as text;
  a file that does not parse is skipped with its line and column. Their `name` is cleaned to 40
  characters. Install gives each a fresh 16-hex id (never the pack's own); an explicit replace
  keeps the id of the same file, so layouts keep pointing at it.
- **Store.** `<data>/packs/installed.json` (id, version, sha256, origin, install time, info,
  kinds, kinds on, the sounds and documents with their checksums, what was skipped).
  `<id>/<version>/` is written from the checked copy in memory into a staging folder, renamed
  into place, each file read-only; every read checks the file's SHA-256. All kinds are on after
  install. `dev/<folder>/` is read again on every list, and the Packs section lists again every
  2 s while it is open and a dev folder exists.
- **Commands.** `packs_list`, `packs_preview_file`, `packs_preview_folder`,
  `packs_cancel_preview`, `packs_install { token, replace }`, `packs_remove_plan`,
  `packs_remove`, `packs_set_kind`, `packs_sound_data { pack, alert, preview }`,
  `packs_documents { kind }` (the designer's hand-off: every look or panel of the packs with that
  kind on, and of the dev folders, as JSON text with its id; with a preview's token, the previewed pack's), `packs_export_options`,
  `packs_export`. The preview is held in memory by a token; install uses that checked copy, not
  the file again. An installed id without `replace` is `needs-decision`; the same bytes again
  are refused. None are on the display window's list.
- **What dangles** on remove: the callout voice or a rule's recorded-voice choice naming the
  pack id (not when a bundled voice pack has that id), and each look or panel the
  cockpit layouts document uses (read by field since step 3). Remove changes no setting.
- **Export** (section 5, pulled into K1 for sounds only): the own sounds an alert rule or a
  Game.log event uses (ticked) and the bundled voice lines the user's choices use (unticked,
  decision 10). A voice line's bytes come from the window's bundled file and are checked like
  any sound. `pack.json` is built from id, name, author, licence and about only.

**Step 2 (2026-12-23): pack sounds in the alert sounds.**

- **Choices.** `SoundChoice::PackSound { pack, sound }`, config `pack:<pack>:<sound>`, for a
  severity, a rule or a Game.log event (`sound` is the sound's alert id in the pack, any alert
  may play it). A voice pack installed as a pack (`sounds.kind: voice`, or an older voice pack
  folder) may be the callout voice (`telemetry_sound_voice = "<pack id>"`) or a rule's
  `voice:<pack>` / `tone_voice:<tone>:<pack>`, as a bundled pack; a bundled pack wins on the
  same id. Pack ids in choices: `sounds::valid_pack_ref` (a bundled id or a content pack id,
  never a Windows device name); the app's manifest uses the same `valid_pack_id`.
- **Resolution.** The core does not read `packs/`: the app builds `InstalledPacks` (packs with
  their sounds switched on: name, voice or not, sounds with the words of an older pack's
  `LINES.md`, until step 3) and hands it to `plan_rule_in` / `plan_event_in` (`TelemetryHost::set_installed_packs`
  at stream start and after every install, remove or kind switch; Test uses
  `alert_test_with`). A pack sound becomes `file: "pack:<pack>:<sound>"`; a voice line of an
  installed pack `voice: { pack, rule }`. Gone or switched off: a rule's own choice is passed
  over (its default plays), a severity or event choice plays the severity's tone, a callout
  voice is spoken by this computer's voice; the choice is kept in `config.toml`, never an
  error. Shared cases in `fixtures/alert-sound-plans.json` (with a `packs` field) keep the TS
  mirror (`soundPlan.ts` with `packSounds.ts`) equal.
- **Where it plays.** The PC's main and display windows: the file loader sends `pack:` ids to
  `packs_sound_data` (on the display window's command list), the same decode, 10 s cap and
  fallback tone as an own file; an installed voice pack's line goes through the same loader.
  **LAN view and the stream overlay get no pack bytes** (no new served route):
  they play the severity's tone, and for an installed voice pack's line the overlay plays
  its stand-in tone and a paired device speaks with its own voice, as when a bundled line
  cannot load.
- **Pickers.** Each Sound menu lists the packs with sounds on as "Pack: <name>" groups (Test
  plays the real alert; the Packs section has Play per sound); added voice packs are an
  "Added packs" group in the Callout voice pickers and under a rule's recorded voices. A saved
  choice whose pack is gone or off shows as "missing: <name>" (the pack's id once removed),
  playing the default.
- **Older builds.** They read `pack:<pack>:<sound>` as no choice (the default plays) and a
  callout voice that is not bundled as the default voice; their next save of the alert
  settings drops those keys (their writer keeps only what they understand). Nothing else in
  `config.toml` changes, and this build's `installed.json` is not read by them.
- **Review of the boundary** (tests in `packs/tests.rs`, `contract/tests_packs.rs`,
  `tests/real_packs.rs`): a preview token is 128 random bits, bound to one store and spent by
  install or cancel; two previews of one pack install once; installs racing on one store leave
  one entry, one version folder and no staging folder (one lock around the index and the
  rename); remove while a sound plays: the window has its decoded copy, a later load is
  not found and the fallback tone plays; a dev folder file swapped for a link after listing is
  refused (how it is compared: step 3); a tampered `installed.json`
  entry cannot name a file outside its pack (alert ids, formats and file names are checked
  again on read, and one broken entry leaves the others); looks and sounds changed on disk
  are not handed over; a voice line for export is capped at 3 MB of base64 before decoding;
  previews held: at most 4 per store, 16 in all. Install and remove change no setting
  (tested on the mock and the real backend); dangling references are shown, never written.
- **Diagnostics.** A "Content packs" section: `<id> <version> (<kinds on>)` per pack and the
  number of dev folders; never a name, author, text, file name or path (tested).

**Step 3 (2026-12-23): security review fixes** (`packs/tests/review.rs`, `sound_strip.rs`).

- **The store's own names.** `store::reserved` is the one list: `installed.json`, `dev` and
  names beginning `.staging-` or `.trash-`. No new or older pack id may be one (a pack named
  `installed.json` used to block every install, and one named `dev` could take the user's dev
  packs with it on remove).
- **Install order.** Staging folder, rename to a folder name nothing has, `installed.json`
  (the switch), then the old copy goes. The new copy never takes the old one's place: when
  `<version>` exists in any case, the folder is `<version>~<8 hex>` and the entry's `folder`
  says so. So a same-version replace and versions that differ only by case are safe on every
  disk, and no step leaves new bytes under old checksums. A failure before the switch takes the
  new folder away again. Files and folders are flushed before the index names them.
- **What may be deleted.** Each folder the store writes has a `.codex-pack` marker naming its
  own place, written first and deleted last. Remove and the sweep delete a folder only with
  the right marker; anything beside it stays, `packs/<id>/` goes only when empty, and a link
  is never followed. The sweep runs the first time the store is opened in a process: staging
  folders, and version folders the index does not name (not when the index cannot be read
  whole). A copy written before the marker existed is dropped from the list on remove, its
  folder stays.
- **The index as input.** Every text of `installed.json` is cleaned and capped as it is read
  (names, author, licence, about, looks, panels, skipped files and reasons); item ids and
  checksums must have their shape.
- **Names.** Windows device names are refused as look, panel and MFD file names too.
- **Dev folder reads.** The opened file must be the one that was listed, so a link put at its
  name or at its folder's is refused. On Unix by device and inode; on Windows by creation time,
  write time and size, because std's file identity there is not stable yet. A junction is a
  link to std and is refused at listing.
- **Export removes tags.** `sound_strip::without_tags` rebuilds each sound: a WAV of `fmt `,
  `fact` where needed and `data`; an MP3 of its audio frames (no ID3v1, ID3v2, APE, nor the
  encoder's Xing/Info frame, so up to about 40 ms of the encoder's padding becomes audible as
  silence); an Ogg with an empty comment header and new checksums. A file it cannot take apart
  with certainty is refused with the reason. The user's own copy is not changed.
- **A choice kept from a removed pack** plays under any later pack of the same id. The preview's
  `named_by` lists the settings that name the id and what they do once the pack is added,
  instead of "changes nothing".
- **An older pack's words** (`LINES.md`) could become an alert's spoken text when the alert had
  no callout and no toast text, and that text is also served by the telemetry bridge and to
  paired devices (which speak it); the overlay serves no words. They are no longer kept or
  used: the alert's id in words stands in ("hull half").

**Step 4 (2026-12-23): packs and the designer (K2's other half, and K3's Export for looks and
panels).**

- **Reading.** `lib/designer/packItems.ts` reads each `packs_documents` text through the import
  preview (`buildPreview`: `parsePanel` / `parseLook` as an import, dangerous buttons never
  kept), only the bare document of the folder's own kind; one that does not read, or whose id is a
  built-in's or not of the layouts grammar, is listed with the reason. The store
  (`designer.packItems`, `panels`, `looks`) reads them again on the `packs` event, which Rust
  sends every window after an install, a remove or a kind switch, and every 2 s while the Designer
  is open and a dev pack is there. The display window may call `packs_documents` (nothing else
  of packs but `packs_sound_data`).
- **Ids.** A design names a pack item by its install id. Dev items are now `dev-` and 16 hex digits
  (they had colons, which the layouts grammar refuses).
- **Missing.** A design keeps `pack_items: { <id>: { pack, name } }` for the pack items it uses
  (cleaned, capped, only ids it uses, never in a shared file), so a missing one is named. Its
  place on the page and the look choice stay.
- **Preview.** `packs_documents { kind, preview: <token> }` gives the previewed pack's documents.
  `ImportItems.svelte` holds the preview parts for both the designer's Import and the pack preview,
  which also draws each item (inert, sample data).
- **Dangling.** `designer/refs.rs` reads the layouts document by field (designs' looks, pages' looks
  and panels, overlay sources) in place of the text match, and names the design, page or overlay.
- **Export.** `packs_export` takes `docs: [{ kind, text }]`, written by `packDocText` (the sharing
  clean-up); Rust refuses a document of another format or with a top-level field a look or panel
  does not have, names the file from the document's name, and reads the pack back. The round
  trip is tested on both sides over `fixtures/pack-export/`.
- **Overlay and OBS.** `overlay_obs_add` takes a panel overlay slot (`panel-1`..`panel-8`) as its
  `id`: the address, name and size come from the saved source, never from the window. The dialog
  and the source list use the same setup as the preset overlays (`OverlayObsSetup.svelte`).

**Step 5 (2026-12-23): second security review** (`packs/tests/review2.rs`, `sound_strip.rs`).

- **A list this version cannot read whole.** `installed.json` is changed, not rewritten from what
  this version understands. An entry that does not read, a kind this version does not know (and
  its items) and any other field go back as they came; an unknown kind only makes that kind
  unavailable. A pack whose own entry does not read cannot be replaced. When the file does not
  read at all, install, remove and the kind switches refuse (`needs-decision`) and nothing is
  written.
- **The way on.** `PacksStatus.index` says `ok`, `partial` or `damaged`, and the Packs section offers
  **Start a clean list** (`packs_start_clean`): the file becomes `installed.damaged-<ms>.json` (a
  name no pack id may take, never replaced), a new list starts with the entries that read, and
  the version folders it does not name are noted in it (`kept_folders`), so no later sweep takes
  them, even after the copy is deleted.
- **No list.** With `installed.json` missing the sweep takes staging folders only. The first
  install then starts a list before it places a folder, noting the folders already there, so a
  folder without a list is never taken for a leftover.
- **What is deleted.** The `.codex-pack` marker also names each file written, with its SHA-256.
  Remove, replace and the sweep delete those files where they are still as written, and the
  folder only when nothing else is in it. A marker without that list (written by builds before
  this step) names no file, so its folder stays.
- **Export.** A WAV whose samples claim more than the file or its RIFF holds, or that take in a
  later chunk, is refused. An MP3's tail tags go before its frames are counted, and a mark of a tag
  not taken apart (Lyrics3, an ID3v2 at the end) refuses the file; a last frame cut short is left
  out. An Ogg page after the end-of-stream page, or a header packet among the audio (a second
  stream that lost its beginning flag), refuses the file. A seeded mutation test runs over all
  three formats.
- **Previews** are refused to the display window by its label, for documents and sounds, and a
  preview's sound is looked up only in the store it belongs to.
- **Dev item ids** also depend on the folder: two dev folders of one pack no longer share an id. An
  id a design kept from before this step reads as missing.
- **Sharing a design** names each pack it copies looks or panels from, with the licence, and can
  leave them out (their panels come off the pages, the HUD look stands in). A pack item that is
  missing leaves no id in the file.

**Built 2026-12-24 (K3, the design part): screens.** `mfds/<name>.json` and the kind `mfd`: the file
the Designer shares for a design, kept as text like a look or panel (`PackKind::Mfd`; people read
"screen"). The window reads it with the import's own parser (`lib/designer/packItems.ts`,
`PackScreen`): its panels and looks are named from the item (`<id>-u0`, `<id>-l0`), only they and
the built-in ones are found, dangerous buttons are out in the preview, live and in a duplicate.
Designer > Screens lists them (`PackScreens.svelte`: Open, Duplicate); `designer.shown` is what a
window can show; the chosen one's name is kept in the window (`VIEW_NAME_KEY`), so its place says
"missing". Export takes the user's screens and a version, author and licence. `needs_app` can be
checked for any app version (`manifest::parse_for`, `read::read_for`).

Not built yet: icons shown; a share code for one item; `bars` (K3); repositories (K4). The line in
Add-ons > Packs that names the community repository shows once `DESIGNS_REPO_URL` (contract/types.rs
and lib/links.ts) has its address.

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
