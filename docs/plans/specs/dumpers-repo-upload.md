---
title: "Dumper's Repo: upload owned blueprints"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
---

# Dumper's Repo: upload owned blueprints

Opt-in upload of owned LIVE blueprints to [Dumper's Repo](https://github.com/Sinedrone-Sentinel/dumpers_repo).
**Release: 2.2** (owner, 2026-12-26). The first version, over the BP Dumper webhook, is on `main` since PR 151 and cannot upload (the webhook refuses it); 2.1.0 has it unless it is hidden there.

## Protocol (theirs)

Their `third-party-blueprints` function for approved apps, as in their
`docs/THIRD_PARTY_BLUEPRINT_API.md` (dumpers_repo PR 542). Not the BP Dumper webhook: that one
is for their own dumper and gates on its version.

- Two checks on every request, either alone is `401`:
  - the app's id, `X-Client-Id: starorg-codex`, on the site's list of approved apps;
  - the member's key, `Authorization: Bearer tp_<48 hex>`, made on the site under Dumper Apps >
    StarOrg Codex and revoked there. A BP Dumper `dr_` key is refused.
- No app secret: upstream had one for a day and dropped it (PR 543), a desktop program cannot
  keep one. Any build can upload, forks and local ones too.
- `GET`: `{ blueprints: [{ internalName, blueprintName }, ...] }`, what the account has
  (bare record keys before PR 544; both are read).
- `POST {"type":"blueprint_received","blueprint":<record key or display name>}`: `200`
  (`duplicate`), `202` ambiguous, `400` unknown.
- `POST {"type":"blueprint_sync","blueprints":[...]}`: counts only (`added`, `duplicate`,
  `skipped`), one notification on the site.
- A minute takes 20 `GET`, 40 single uploads and 4 batches per key, then `429`.
- No version check, no heartbeats or session events.

## Behaviour

- A built-in plugin, **Dumper's Repo** (`tools.starorg.dumpers`, third party), off by default,
  then the sync key (keyring or private file).
- "Sync now": read the account's list, send what is missing (also what was removed on
  the site since), retry names not placed before.
- More than three to send go as one batch; the account is read again and what it does not
  show (by record key, or by a display name only one of its blueprints has) is asked one by one (1.6 s apart), which gives each name's outcome.
- "Send new blueprints automatically" (off): every 20 s read new log lines; request only when a
  blueprint has no outcome yet. After a failure wait 10 minutes, or a day for a refused key or
  app.
- LIVE's store only, every character and the unattributed set.
- Local ids are record GUIDs the server does not know: the record key comes from game data,
  else the display name is sent.
- `dumpers.json` beside the blueprint files keeps each name's outcome; a new key clears it.

## As built: the plugin (2.2)

The owner looked for "the dumpers plugin" under Add-ons and asked for a full plugin there
(2026-12-26). As built:

- Manifest `app/src-tauri/src/plugins/dumpers/plugin.toml`: `party = "third"`, `net` = the one
  host `dcyugmcvlmhlfmillzma.supabase.co`, `trusted` = `game-log` (new unlocks), `app-data`
  (owned blueprints, `dumpers.json`, the key) and `game-data` (record keys). No signal, key
  press or `USER.cfg`.
- One source of truth: the plugin's switch **drives** `network.dumpers` in `app.json` (the 2.1
  Settings switch), as Developer tools drives Developer mode. No migration step is needed and
  none can lose data: whoever had the switch on has the plugin on; the key stays in the keyring
  slot `dumpers-repo`. Off: `dumpers_sync` answers `network-off` and the automatic run makes no
  request (tests: `contract::tests_plugins::dumpers_repo_is_the_network_switch`,
  `tests/real_backend.rs` `dumpers_plugin_keeps_the_2_1_switch_and_off_sends_nothing`).
- Its page (Settings > Add-ons > Plugins > Dumper's Repo): Sync key (save, replace, remove),
  Upload (status, Send new blueprints automatically, Sync now, last result) and What is sent.
  Blueprints shows a Dumper's Repo card under StarOrg Tools while it is on, nothing while off.
  Both read one store (`app/src/lib/stores/dumpers.svelte.ts`).
- Online and privacy keeps the row in its connections count ("Dumper's Repo plugin") and,
  where the switch was (`#net-dumpers`), one line with a link to the plugin's page.
- No contract command was added or changed; the wire protocol is as above.

Code: `crates/starorg-net/src/dumpers.rs`, `app/src-tauri/src/contract/real/dumpers.rs`,
`app/src-tauri/src/plugins/dumpers/`, `app/src/components/settings/plugins/DumpersPluginPage.svelte`,
`app/src/components/blueprints/DumpersCard.svelte`.

## Not covered

- Contract definition ids (the owned store does not keep them), so some names several
  blueprints share stay "mark by hand".
- The CLI: it has no HTTP client for this.
