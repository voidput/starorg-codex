---
title: Release notes 2.4.0
tags: [docs]
updated: 2027-01-01
---

# Release notes 2.4.0

The text for the top of the 2.4.0 release and its changelog entry. The app shows its first 40 lines
under **What's new** as plain text. How to put it in place: [release](release.md#release-notes-by-hand).

<!-- notes start -->

## StarOrg Codex 2.4

Your settings, blueprints, ships, cockpits, backups and installed plugins stay as they are.

### New

- A plugin from a file is called by its own name, with the name you gave its maker beside it, instead of Private plugin 1. If an update changes the name, the review says so first.
- A plugin can work with a server of your own: you enter its address on the plugin's page. You can change or remove it there.
- Plugins from a file also work in the Microsoft Store version. Pick the `.zip` under Settings > Add-ons > Plugins. They come from other makers, and StarOrg does not check them.

- Two-way buttons for your cockpits: one key shows gear up or down, and a press does the other. In the Designer under Controls, for gear, lights, doors, shields, weapons and more.
- The game does not report doors, door locks and VTOL reliably. Their key shows what you last sent, and both choices until then.
- The ready-made gear, door and switch panels use the new buttons.

### Changed

- Opening doors, and turning shields or weapons off, takes a short hold on a two-way button.
- A button that changes with its state takes no press while that state is moving.

### For plugin makers

- Plugins made for 2.3 keep working. One that lets the user enter a server needs `min_app = "2.4.0"`. The guide "Plugins from a file" shows how.

### Fixed

- Linux: a newer D-Bus library without a known security fault.

<!-- notes end -->

## Before publishing

- [ ] Every line above is in the final build.
- [ ] The version in the release pull request's title is 2.4.0.
- [ ] A plugin with `user_server` was connected to a real server in the built app.
- [ ] Store: the listing and the tester notes of [store-listing](store-listing.md) are in the submission, with the
      sample plugin as a `.zip`.
