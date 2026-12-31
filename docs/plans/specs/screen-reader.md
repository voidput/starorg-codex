---
title: "Screen reader (OCR) that plugins extend"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-30
---

# Screen reader (OCR) that plugins extend

Owner ask (2026-12-30): text reading in the app, extended by plugins, started by a
[global key](hotkeys.md), on Windows and Linux. Nothing is built. This is the base that
[mining auto-read](mining-auto-read.md) becomes the first user of.

## The idea

The app takes the picture and reads it. A plugin says **what to read**, and gets **the values, never
the picture**. That keeps rule R37 of the [threat model](v2-threat-model.md) (no pictures for
third-party plugins) and still lets plugins add readers.

```
key or switch -> capture the game window -> cut the reader's regions -> read text
              -> check against the reader's fields -> values -> app or plugin
```

## A reader

Data in a plugin package or in the app, no code:

```toml
[[reader]]
id = "mining-scan"
title = "Mining scanner"
when = "key"                    # "key": one picture for each press; "live": while its switch is on

[[reader.region]]               # share of the game picture, anchored so ultrawide works
anchor = "right"
rect = [0.70, 0.30, 0.28, 0.35]

[[reader.field]]
name = "mass"
label = "MASS"                  # the word beside the value
type = "number"
min = 0
max = 1000000
```

- Field types: `number` (with a range) and `word` (from a list in the reader). A value outside is
  dropped, never guessed.
- `text`, free text, can hold names and chat. Built-in readers only.
- A sandboxed plugin gets the fields through a new grant, `screen_text`, and may publish its own live
  values from them (sandbox spec, 22.11), so panels and overlays can show them.

## Rules

1. Off by default, a switch for each reader, and a visible mark while a live reader runs.
2. Only the game window, only while it is in front, only the reader's regions.
3. A picture stays in memory until it is read. Never saved, sent, logged or given to a plugin.
4. The grant shows the regions drawn on a sample screen and lists the fields.
5. The app presses nothing with what it read.

## Platform

| | Capture | Note |
|---|---|---|
| Windows | Windows.Graphics.Capture on the game's window | the Store build's rights are to be checked |
| Linux, Wayland | ScreenCast portal with a restore token | asks once, if the desktop keeps the token; brings in PipeWire |
| Linux, X11 | the window's picture from the X server | |

**Reading engine, to be settled by a trial:** one engine for both systems (recommended: same results,
one set of tests; candidate: the Rust crate `ocrs` with its model files), or Windows.Media.Ocr on
Windows and Tesseract on Linux (smaller, but two behaviours and a package to install).

## Steps

1. Trial, outside the app: owner's screenshots of the scanner and the refinery, each engine, share of
   fields read right. Stop here if it is under 95 %.
2. Capture on both systems, with a **Read once** button that shows only the values.
3. The key `screen-read`, and the built-in mining reader.
4. Readers from plugins: the manifest, the `screen_text` grant, the threat model's new rule, the check
   that no picture leaves.
5. Live reading.

## Questions for the owner

1. Plugins get checked values only, never pictures: agreed? (recommended: yes)
2. Start with one picture for each key press, live reading last? (recommended: yes)
3. Screenshots for the trial: scanner and refinery, several resolutions, names covered. They stay out
   of the repo.
4. One engine for both systems, if its size (model files in the download) is acceptable?
