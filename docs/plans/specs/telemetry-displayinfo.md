---
title: "Live telemetry: the displayinfo line and this PC's fps"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Live telemetry: the displayinfo line and this PC's fps

Owner request: when Live telemetry is used, the app should try to set the game's telemetry
lines in the channel's `USER.cfg` (read at game start). The game knows four:

| Line | What it does | The app |
|---|---|---|
| `server.game.telemetry.enabled = 1` | frame data (required) | written while Live telemetry is on (since the first telemetry build) |
| `server.game.telemetry.trigger.actions.enabled = 1` | lets programs press game actions | written only with "Metrics + actions" (since the first telemetry build) |
| `server.game.telemetry.debug.displayinfo = 1` | adds the game's debug values (fps, frame and GPU time, shard) to each frame | **new: written whenever the telemetry line is there** |
| `server.game.telemetry.passphrase = <value>` | fixed passphrase; without it the game makes one and saves it in the profile | never written; read only (owner question 1) |

## 1. The third managed line

`starorg_core::usercfg::TELEMETRY_DISPLAYINFO` (`key: telemetry-displayinfo`, ledger
`data/cfg/<hash>.telemetry-displayinfo.json`), in `MANAGED` with the language, telemetry and
triggers lines. The same rules as the other two: links followed, the real file edited in
place, line endings kept (CRLF stays CRLF), the reference copy `<hash>.before.cfg` made before
the first change, one ledger per real file and line, the per-file lock, a line edited by the
user since is left alone on release ("changed since"), and the "we created the file" fact
handed over so the last line out removes a file the app created.

`telemetry::configure_user_cfg` decides:

- **On:** adopt the telemetry line (with `replace_other` as before); then the triggers line
  only with "Metrics + actions"; then the displayinfo line whenever the telemetry line is
  really there (`AlreadySet` or `Written`, the same test the triggers line uses). Turning
  "Metrics + actions" off keeps the displayinfo line.
- **Off:** release displayinfo, triggers, telemetry (the reverse order).
- **The user's own value is theirs.** The displayinfo line is adopted with
  `replace_other = false` always: a `displayinfo = 0` (or any other value) is never replaced,
  not even when the user clicks "Replace" for the telemetry line. It is reported
  (`needs-decision` with the value, badge "Set to 0" in Settings) and never asked about: the
  Replace prompt looks at the telemetry and triggers lines only.
- **Optional, so never fatal.** An error on the displayinfo line (read-only file or folder,
  lock busy, too big) is `LineChange::Failed { reason }`; the other lines and the switch go
  on, and the reason is one warning (`"<CHANNEL>: USER.cfg not changed for <line>: <reason>"`)
  shown as the usual "USER.cfg not changed" toast. No retry loop: the next write is the next
  user action. An error on the telemetry or triggers line stays an error of the whole change,
  as before (the switch is not saved; rollback as before).

Contract: `TelemetryChannel.displayinfo_line` (state of the line in the target's USER.cfg),
`TelemetryConfigureResult.displayinfo_line` (what happened), `LineOutcome::Failed` (TS
`'failed'`). Mocks (Rust and TS) write and release the line with the telemetry line.

## 2. When the app writes USER.cfg, and under which consent

Found by reading every `configure_user_cfg` caller (`app/src-tauri/src/contract/real/telemetry.rs`):
the app writes USER.cfg **only inside `telemetry_configure`**, which runs on a click in
Settings > Advanced > Experimental > Live telemetry: the mode (Metrics / Metrics + actions /
Off), the channel picker, the port, the "More from Live telemetry" switches, and now "Add it".
Nothing writes it at app start, at stream start, from the Live telemetry screen or from the
CLI. The consent is the one the user already gave by choosing Metrics: the Settings box lists
every line the app writes ("What it changes in USER.cfg").

So no new silent write path is added:

- Switching on, changing the channel (the old channel's lines are released, the new one gets
  all of them) and any other save while on now also add the displayinfo line.
- A user who switched on with an older build has the two older lines and no displayinfo line.
  Settings shows the third row with "Not there" and an **Add it** button (only while on, the
  telemetry line set and the displayinfo line missing); it re-sends the saved switches, which
  adds the line. On the Live telemetry screen, the "Waiting for the game" hero names the
  missing line with its existing Settings button (before the game starts, when adding it still
  counts). That hint is optional: it never hides the "game closed" away card (`awayShown`). A toast after adding: "Restart the game: it reads the displayinfo line at start."
  The Settings box says "The game reads USER.cfg at start: restart it after a change."
- The CLI has no telemetry, doctor or status output that lists these lines (it only reads the
  language line), so there is nothing to add there.

## 3. What the line unlocks: this PC's fps, frame time, GPU time and shard

Paths (`game.debug`, `GameDebugInfo`, field numbers from the schema the game exe carries):
`fps` (1, float), `frame_time_ms` (2, float), `gpu_ms` (5, optional float), `shard_id`
(10, optional string). `shard_name` (11), `main_thread_ms`, `render_thread_ms`, VRAM and the
server block are not read here (the server block's `fps`, ping and packet loss were already
read by the server health score, `ServerNet`).

**UNVERIFIED:** no real frame has carried `game.debug` yet (it needs this very line). Each
value is a code comment marked UNVERIFIED, hidden when absent, and a 0 (proto3's unset float)
or less is "no value", never shown as 0.

- Rust: `starorg_telemetry::frames::ClientPerf` (`fps`, `frame_time_ms`, `gpu_ms` at 1
  decimal, `shard_id` folded to 64 characters, `shard_short` like `USE1B · 010`) as
  `Snapshot.perf`, `None` without the block. TS twin `TelemetryPerf` and `snapshotFromRaw`'s
  `perfOf`, compared with the Rust snapshot on the regenerated samples. The synthetic schema
  and mock frame carry the four fields (shard `mock_use1b_0_001`).
- Shown as "This PC" (Your fps, Frame time, GPU time; never labelled server fps) on the
  Session tab's Server card, which renders only with Game.log events and Missions on. Without
  that card (Metrics only, or Missions off) the Now tab shows the same values, or the missing
  note, as one compact line (`ThisPcLine`, `perfLineShown`), so the line the app writes is
  visible for every user. A value that rounds to 0 is no value; below 1 fps keeps a decimal.
- Held 30 s after the last frame that had the block (the game may send `game` on some frames
  only; the UI gets at most 10 frames a second), timed by frame arrival, dropped on a new
  stream.
- **Shard precedence:** Game.log's shard (`GameLogView.session.shard`) wins; the frame's
  shard shows only when Game.log names none (Game.log events off, which the Now tab line
  covers). The app's own files never take the frame's shard id (the shard history file keeps
  what it kept before: Game.log's shard name and the 12-hex node hash). Raw frames do carry
  it, so with Record sessions on a recording holds it, and the localhost bridge serves it.
- When frames come but carry no `game.debug`, the card says so in one line: "show after the
  next game start" when the line is in USER.cfg, "need the displayinfo line ... then restart
  the game" when it is not, nothing when the user set their own value.
- History: fps is not recorded in the graphs' history (the series list, its contract and the
  graphs would all change; not cheap).

## 4. Passphrase

Not written, never invented. The read path is unchanged and still prefers what its doc says:
the game profile's `GameTelemetryPassphrase` (what the game itself saved), then
`server.game.telemetry.passphrase` in USER.cfg. It goes only into the loopback call's
`authorization` header (marked sensitive); `Passphrase`'s `Debug` prints `Passphrase(..)`
(pinned by a test). Audit: no log, error, status or diagnostics path prints it; the USER.cfg
line states the app reports cover the managed lines only. New test: a USER.cfg with a
passphrase line never shows its value in a configure result or status. The reference copy
`<hash>.before.cfg` the app keeps in its own data folder (made on the first write of any
managed line, kept after Off) is the file as it was except a passphrase line, which
`usercfg::reference_text` replaces by a comment naming the cvar (language line and telemetry
lines alike; test `reference_copy_never_keeps_the_passphrase`).

## Tests

- Core (`crates/starorg-core/src/telemetry/tests.rs`, temp files): fresh file (three lines,
  CRLF kept), the two older lines present and the third added without a switch off/on, the
  user's `displayinfo = 0` kept with and without `replace_other` and left on release, our
  line edited since (left, `changed-since`), a file that cannot be written (displayinfo
  `Failed`, other lines fine, nothing written), a missing folder (error, no panic), off
  releases all three, triggers off keeps displayinfo.
- Frames (`frames.rs`): with and without `game.debug`, zero / negative / sentinel / non-number,
  server fps not taken as client fps, the mock frame.
- App: the real backend on a fake install (older setup gets the line on the next configure,
  the user's value never replaced, no passphrase in any result), the mock backend's outcomes,
  the TS mirror of `LineOutcome`, samples regenerated; TS tests for the snapshot twin,
  `shardShort`, the card items, the missing note and the hero.

## Owner questions

1. **Let the user set a fixed passphrase from the app?** Recommendation: not now. The game
   already makes one and saves it in the profile, which the app reads; a fixed one only helps
   tools that cannot read the profile. If wanted later: an explicit field in Settings that
   writes a value the user typed (never generated by the app), as a managed line with the same
   ledger rules, shown masked, never logged, and taken out on Off.
2. **Show this PC's fps on the glance bar too?** Without the Server card the Now tab already
   shows a compact "This PC" line. Recommendation: yes, after the in-game check below.
3. **In game:** confirm that `game.debug` arrives with the line on, how often, and that `fps`
   and `frame_time_ms` mean the client's own frame. Until then the values stay marked
   UNVERIFIED.
