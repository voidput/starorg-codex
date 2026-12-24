---
title: "Dumper's Repo: upload owned blueprints"
tags: [docs, plans, specs]
status: active
updated: 2026-12-24
---

# Dumper's Repo: upload owned blueprints

Opt-in upload of owned LIVE blueprints to [Dumper's Repo](https://github.com/Sinedrone-Sentinel/dumpers_repo).
**Release: 2.1.** Not merged before 2.0 is out, and not before the server accepts this client.

## Protocol (theirs)

`log-watcher-webhook`, as in their `scripts/bp-dumper-shared/PROTOCOL.md`.

- `Authorization: Bearer dr_<48 hex>`, the user's own key.
- `GET`: `{ blueprints: [record key, ...] }`, what the account has.
- `POST {"type":"blueprint_received","blueprint":<record key or display name>}`: `200`
  (`duplicate`), `202` ambiguous, `400` unknown, `426` client too old.
- No heartbeats or session events are sent.

## Open: the version gate

The server answers `426` to any `X-Dumper-Version` below the official dumper's (1.33.1 on
2026-12-24). We send `X-Dumper-Client: starorg-codex` and our own version, and do not claim to
be the official dumper. The upstream change (the webhook lists `starorg-codex` as a third-party
client, no version gate) is prepared on `feat/webhook-third-party-client` of dumpers_repo. Until
it is merged and deployed every run ends with "does not accept StarOrg Codex yet" and nothing is
uploaded.

## Behaviour

- Switch "Upload blueprints to Dumper's Repo" (off), then the key (keyring or private file).
- "Sync now": read the account's list, send what is missing (also what was removed on
  the site since), retry names not placed before.
- "Send new blueprints automatically" (off): every 20 s read new log lines; request only when a
  blueprint has no outcome yet. After a failure wait 10 minutes, or a day for a refused key or
  client.
- LIVE's store only, every character and the unattributed set.
- Local ids are record GUIDs the server does not know: the record key comes from game data,
  else the display name is sent.
- `dumpers.json` beside the blueprint files keeps each name's outcome; a new key clears it.

Code: `crates/starorg-net/src/dumpers.rs`, `app/src-tauri/src/contract/real/dumpers.rs`,
`app/src/components/settings/DumpersSection.svelte`.

## Not covered

- Contract definition ids (the owned store does not keep them), so some names several
  blueprints share stay "mark by hand".
- The CLI: it has no HTTP client for this.
