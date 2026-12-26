---
title: "Content packs: sounds, looks, panels, screens and overlays you add to the app"
tags: [docs]
updated: 2026-12-25
---

# Content packs: sounds, looks, panels, screens and overlays you add to the app

A content pack is a folder, or the same folder zipped as a `.codexpack` file, holding alert
sounds, looks, panels, whole screens and stream overlays. Packs are listed under **Settings > Add-ons > Packs**. A pack is data
only: nothing in it runs, reaches the network, presses a game action or changes a setting. The
spec is [v2-content-packs](plans/specs/v2-content-packs.md).

## Adding a pack

- **Add from a file** (a `.codexpack`) or **Add from a folder** opens your system's file
  dialog. The app reads the pack and checks it in memory, then shows a preview: its name,
  author, licence and about text, every screen, stream overlay, sound (with **Play**), look and panel it adds, what was
  skipped and why, and any kind this version does not know. Screens are drawn page by page, looks and panels
  one by one, with
  sample data (nothing presses), each button's label beside the action it really presses,
  dangerous buttons named and removed, contrast failures and what needs a newer version. Nothing is written until you click
  **Add pack**.
- If a pack with the same id is installed, the preview says which version, and **Replace**
  needs its own tick box. The very same pack twice is refused. A screen, look or panel of the same file
  keeps its place in your layouts after a replace.
- Adding a pack turns nothing on in what you use: each kind has a switch (on after adding), and
  being on only means it is offered in its picker. Nothing is picked for you.
- If your sound settings already name the pack's id (a choice kept from a pack you removed),
  the preview says which, because those alerts play the new pack's sounds once you add it.

## What a pack may hold

```text
my-pack/
  pack.json            format, version, id, name, pack_version, author, licence, about, kinds
  icon.png             optional, 256 x 256 at most
  LICENSE              optional, plain text
  sounds/<alert id>.<wav|ogg|mp3>
  looks/<name>.json
  panels/<name>.json
  mfds/<name>.json     whole screens
  overlays/<name>.json whole stream overlays
```

- `pack.json` needs `"format": "starorg-codex-pack"`, `"version": 1`, an `id` (3 to 64 of
  `a-z 0-9 . -`), a `name`, a `pack_version` and the `kinds` it holds (`sounds`, `look`,
  `panel`, `mfd` for screens and `overlay` for stream overlays). `needs_app` refuses a pack made for a newer app and says which
  version it needs. A kind this version does not know is left out; the rest still adds.
  App versions before 2.2 refuse a pack with a folder `overlays/`: give such a pack
  `"needs_app": "2.2.0"`, so they say why.
- **Limits.** A `.codexpack` of at most 32 MB, 64 MB unpacked, 256 files, 8 MB a sound file and
  256 KB a JSON file. Only the names above; no other files or folders, no links, no encrypted
  entries, no archive inside the pack, nothing compressed suspiciously far. Anything else
  refuses the whole pack with the reason.
- **Sounds** are checked by the same code as your own alert sounds (WAV, Ogg or MP3, read from
  the content, at most 2 MB and 10 s each). A sound that does not pass, an alert id this version
  does not have, or a FLAC file (not read in this version) is skipped and named; the rest of
  the pack still adds.
- **A screen** is a whole design for one display: its pages, with the panels and looks they use. The
  file is what the Designer's **Share** saves for a design, renamed. A pack may hold screens only.
- **Screens, looks and panels** are kept as their JSON text. The designer checks each one when you
  open it; the pack itself gives them nothing to run. The designer reads a look of up to 64 KB.
- Names, author, licence and about text are shown as plain text with control and
  direction-override characters removed.
- **Older sound packs.** A folder with only the older `pack.json` (`name`, `author`, `kind`
  voice or tones) and sound files beside it reads as a sounds pack, named by the folder. The
  voice packs bundled with the app read exactly as the app reads them today.
- The `bars` kind comes in a later version; a pack that lists it adds the rest.

## Where packs are kept

In the app's data folder, beside your other app data (never in the game folder):

```text
packs/
  installed.json       id, version, checksum, where it came from, which kinds are on
  <id>/<version>/      the checked files, read-only (with ~ and 8 characters after the version
                       when that name is taken)
  dev/<folder>/        a pack you are making
```

Every read of an installed file is checked against the checksum taken when it was added; a
file changed on disk is not used.

**If the list cannot be read** (`installed.json` damaged, or written by a newer version), the Packs
section says so and nothing is written over it. Packs with an entry this version cannot read are
kept as they are and not shown. **Start a clean list** keeps the file as
`installed.damaged-<time>.json` and starts a new one with the packs that do read; no pack folder is
deleted, so a pack can be added again from its folder.

The diagnostics report (Settings > Storage and help) lists each pack by id, version and the
kinds switched on, and how many local folders there are; never a pack's name, text or files.

**Making a pack:** put its folder in `packs/dev/`. It is listed as **local** and read again
every two seconds while the Packs section is open, so an edited look or panel shows up within a
couple of seconds, with any error named by file and line.

## Using pack sounds

- Every Sound menu (Settings > Add-ons > Live telemetry > Alerts and sounds: by severity, per rule, per
  Game.log event) lists each installed pack with sounds switched on as **Pack: <name>**, each
  of its sounds by name. Any alert can play any sound of a pack. **Test** plays the real alert;
  **Play** in the Packs list plays one sound.
- A voice pack (recorded callouts) is listed under **Added packs** in the **Callout voice**
  pickers and among a rule's recorded voices, like the bundled voices.
- If the pack is switched off or removed, the choice stays and shows as **missing: <name>**:
  the alert plays its default sound (the severity's tone) and callouts are spoken by this
  computer's voice. Turn the pack on again or add it back and the choice plays again.
- **Where they play:** on this computer only (the main window and the display window). LAN
  view devices and the stream overlay never receive a pack's sound: they play the severity's
  tone instead. (Your own sound files do go to a paired device with its sound on; the stream
  overlay gets neither.)
- **Older versions of the app** read a pack sound choice as the default and a voice pack that
  is not bundled as the default voice; if an older version saves the alert settings, those
  choices are gone.

## Using pack screens

- **Cockpits** lists them below your own and the ready-made ones, under **Pack: <name>**, read-only.
  **Open** and **Open on…** work as for your own, except that a phone or tablet shows none from a
  pack. **Overlays & screens > Designer > Screens** lists them too, with **Open** (live in this window) and
  **Duplicate**. Their buttons press through Allow game actions like any other; dangerous ones were
  removed.
- **Duplicate** makes a design of your own, with its own copies of the panels and looks, and opens it
  for editing. Your own designs stay limited to 16; pack screens do not count.
- Remove the pack or switch its screens off, and a window that showed one says **missing: <pack>:
  <screen>** until you pick another design or the screen is there again. **Remove** names it first.
- LAN view and the stream overlay never get a pack's screen.

## Using pack overlays

- **Overlays & screens > Designer > Overlays** lists them under **Pack: <name>**, read-only. **Use this** makes
  one of your own, with its own copies of the panels and looks: only your own go on stream. CrimeStat and alert
  sounds are off on it until you turn them on.
- Removing the pack or switching its overlays off changes nothing on the ones you made from it.

## Using pack looks and panels

- **Overlays & screens > Designer** lists the looks and panels of every pack with that kind switched on under
  **Pack: <name>**, read-only: open one to look, **Duplicate** for a copy of your own to change.
  A file that does not read is listed with the reason. Dangerous buttons of a pack panel are
  always removed; a duplicate does not bring them back.
- They can be placed on a screen design and picked as its look, straight from the pack.
- Switch the kind off, or remove the pack, and the design keeps its place for it: the panel reads
  **missing: <pack>: <panel>**, the look picker **missing: <pack>: <look>** (drawn in the HUD look).
  Nothing is taken out of the design; switch it back on and it is there again. A pack that was
  removed and added again gets new ids, so place its items again (**Replace** keeps them).
- **Use as overlay** copies the panel (and a pack's look, if picked) into yours first.
- Sharing a design puts copies of the pack panels and looks it uses in the file. The dialog names
  each pack and its licence; keeping to it is your responsibility. Untick **Include the packs'
  looks and panels** to leave them out: their panels come off the pages and the HUD look stands in.
- A **local** pack in `packs/dev/` is read again every two seconds while the Designer is open.

## Removing a pack

**Remove** says what goes and what will point at nothing afterwards: each design, page and
panel overlay that uses one of its looks (drawn in the default look instead) or panels (its place
shows "missing"), or an alert setting that names it. Removing deletes only the files the app wrote
for the pack: a file you put in its folder, or changed there, stays. Copies you made from it and
your settings stay as they are.

## Export a pack

**Settings > Add-ons > Export a pack** saves your own screens, stream overlays, looks and panels, and the sounds your
alerts use, as a `.codexpack`: type an id, name, version (three numbers, like `1.0.0`; raise it with
each update), author and about, pick a licence (CC0, CC BY, CC BY-SA, MIT, or **Other** to type one),
tick what goes in, then pick where to save it.

- Your own sounds start ticked. Callouts recorded for the bundled voice packs start unticked:
  whether they may be shared on is not settled yet.
- Your own screens, overlays, looks and panels start unticked. Each goes in as sharing writes it: rebuilt from
  the fields it has, without its id. A screen or an overlay brings copies of the panels and looks it uses; when
  some come from another pack, the line names it and its licence, and keeping to that is up to you. Whoever adds the pack gets equal content, except
  that dangerous buttons are removed there, as on any import.
- Only what you tick and type goes in. No handle, path, device name, token, setting or session
  data can be in the file; each sound is named by its alert id.
- Tags inside a sound (artist, title, comments, cover art, recorder notes) are removed from the
  exported copy; your own file stays as it is. A sound whose tags cannot be removed safely is
  refused with the reason: save it again as a plain WAV, MP3 or Ogg.
- The app re-licenses nothing: sounds you did not make are your responsibility.

## Not in this version

- Pack icons are kept but not shown.
- Pack repositories (finding packs online) come later; 2.0 is files and folders only.
