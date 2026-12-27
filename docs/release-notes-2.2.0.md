---
title: Release notes 2.2.0 (draft)
tags: [docs]
updated: 2026-12-27
---

# Release notes 2.2.0 (draft)

The text for the top of the 2.2.0 release and its changelog entry, gathered while 2.2 is built.
How to put it in place: [release](release.md#release-notes-by-hand).

<!-- notes start -->

## StarOrg Codex 2.2

Your settings, blueprints, ships and backups stay as they are.

### Good to know

- Coming from version 0.2 (StarOrg Strings)? Start version 2.0 once before you update: 2.2 no
  longer moves the old `starorg-strings` folders. It says once in Activity where they are and
  never reads, moves or deletes them.
- The `starorg-strings` command is no longer installed; call `starorg-codex`.
- Launch hooks written by 0.2 show as Broken: press Remove hooks, then install them again.
- Five new item text switches, on in Everything only: the ships a paint fits, where goods are
  illegal, what food, drink and medicine do, storage of armour and clothing, and bombs, bomb
  racks and countermeasures. In `profile.toml` they are `paint_ships`, `law`, `consumables`,
  `containers` and `ordnance`. Going back to an older version: it skips these keys with a
  warning; reset the Enhancements settings or delete the keys to silence it.

<!-- notes end -->
