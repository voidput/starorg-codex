---
title: Release notes 2.2.0 (draft)
tags: [docs]
updated: 2026-12-26
---

# Release notes 2.2.0 (draft)

The text for the top of the 2.2.0 release and its changelog entry, gathered while 2.2 is built.
How to put it in place: [release](release.md#release-notes-by-hand).

<!-- notes start -->

## StarOrg Codex 2.2

Your settings, blueprints, ships and backups stay as they are, as long as they are already in
the `starorg-codex` folders (every install that started version 0.3 to 2.0 once).

### Good to know

- Coming from version 0.2 (StarOrg Strings), or did an earlier move of the old
  `starorg-strings` folders fail? 2.2 no longer moves them. When it finds old settings and no
  new ones, it stops at start before creating anything and shows the two ways to keep them:
  start version 2.0 once (it moves them), or move the folders by hand. **Start fresh anyway**
  (after a second question) starts with empty settings instead. The old folders are never read,
  moved or deleted.
- The installer no longer makes the `starorg-strings` command (an old link it made still runs
  `starorg-codex` until you delete it); call `starorg-codex`.
- Launch hooks written before 0.3 show as *Old block*: press Remove hooks, then install them
  again.

<!-- notes end -->
