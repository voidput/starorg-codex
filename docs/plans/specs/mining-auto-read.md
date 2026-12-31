---
title: Mining auto-read (scanner and refinery screens)
tags: [docs, plans, specs]
status: draft
updated: 2026-12-27
---

# Mining auto-read (scanner and refinery screens)

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Spec in 2.3; build no earlier than its threat-model
change is agreed. Biggest privacy job of the list.

## What the player gets

Opt-in: while the game window is in front, the app reads the mining scanner (rock mass,
resistance, instability, composition) and the refinery screen, and fills the signature lookup,
[ore targets](ore-targets.md) matches and refinery orders without typing.

The capture and the text reading are the [screen reader](screen-reader.md)'s, which plugins extend
(owner, 2026-12-30); this page keeps what is the mining reader's own.

## Rules (must hold)

- Off by default; its own switch; a visible "reading the screen" indicator while on.
- Reads only while the game window is focused; stops at once otherwise.
- Never saves, sends or logs pictures; only the parsed numbers and words leave the reader.
- Reads only the screen regions it needs (scanner panel, refinery terminal), not the desktop.
- A new **`screen`** permission in the [threat model](v2-threat-model.md) (T19, rule R37):
  granted to the built-in reader only, never to third-party plugins.

**Built so far (2026-12-27):** the plugin manifest knows `[capabilities] screen = true`. The
plugin host refuses it for every third-party plugin and, for now, for first-party ones too
("not available in this version"). No reader exists yet.

## Platform

- Windows: the system text reader (Windows.Media.Ocr).
- Linux: Tesseract (system package, optional); without it the feature is off with a note.
  Capture on Wayland needs the portal (asks each session) — check KDE behaviour first.

## Open

1. Capture API per platform and the Wayland portal prompt.
2. Accuracy target on the game's fonts and HUD colours; test set of screenshots (made by the
   owner, kept out of the repo if they show player names).
3. Store build: is screen capture allowed under its capabilities?
4. Threat-model text for `screen`: written as T19; the owner still has to agree it before the
   reader is built.
