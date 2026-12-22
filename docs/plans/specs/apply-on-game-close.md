---
title: Apply when the game closes
tags: [docs, plans, specs]
status: active
updated: 2026-12-21
---

# Apply when the game closes

Apply writes into the game folder, so it never runs while the game of that channel runs. Until
now the header's **Apply to LIVE** was greyed out then, and you had to come back after quitting.
Owner ask (2026-12-21, on a screenshot of the header's Apply): "can we make a setting to hit
apply on game close", then: "maybe if u click [Apply] when its greyed out ... it changes to a
yellow apply when game closes. also a option to always auto apply if needed and game is
closes/closed".

## What it does

1. **Apply when game closes** (one channel, one time). While the game of the current channel
   runs, the header's Apply is not greyed out: it is a yellow (warning tone) button **Apply when
   game closes**. A click queues it: the button becomes **Will apply when LIVE closes** (outlined,
   pressed look, `aria-pressed="true"` with a fixed accessible name "Apply when LIVE closes");
   a second click cancels. Home's "Close the game" box offers the same toggle, the footer says
   **Apply queued: LIVE (when the game closes)**, Backups' "On LIVE now" card says it is queued,
   the command palette has the same entry, and **Save & apply** (Enhancements, Ships, the
   unsaved-changes dialog) saves and queues ("Save & apply when game closes"). Unsaved edits on
   the open screen: queueing asks first (the same dialog as Apply); if the apply later runs with
   a draft still open, its message says the unsaved changes were not included. Another tool's
   file in place: not queued at all (a message says to close the game and use Apply). When the game
   has been gone for 5 seconds (two status reads apart, so a game that comes straight back does
   not count) the apply runs once, through the same path as the button: the same checks in the
   backend (game running, launcher installing, `Data.p4k` being written, the channel lock), a
   backup first, the same progress in the header, the same Activity line plus
   `LIVE: Applied automatically (game closed)`, and a toast. Whatever happens, the queue is used
   up: on a failure it says why and does not retry. Nothing to apply then (the file already
   matches): it says so (a message and an Activity line through `note_auto_apply`) and writes
   nothing. Another tool's file in place by then: it does not replace it and asks for Apply by
   hand (the button's confirm), also in a message and in Activity.
2. **Always apply automatically when needed** (Settings > Game > Install, off by default, in the
   settings search). A set-up channel whose status is stale (the header says **Re-apply needed** or
   **Game updated**) is applied by itself when its game closes, when the app starts (the first
   status read with the settings known) and when the launcher updated the game while the app
   runs (once the game files have stayed the same for 20 seconds). Never while the game runs,
   never over another tool's file (one Activity line per change set says so, no message), and at
   most once per (channel, game build, change set) while the app runs, so a failing apply cannot
   loop. A skip (a guard that passes: the launcher installing, `Data.p4k` being written, the
   channel lock held by a launch hook or the CLI past the app's 20 s wait, the game back) is not
   an attempt: the next trigger tries again. Triggers are discrete events (an exit, the app
   start, a settled update), never a timer, so this cannot loop either. The header shows
   **Automatic apply on LIVE: game closed** (with an alarm icon; the channel stays visible in a
   narrow window) beside the progress while it runs; Activity says `LIVE: Applied automatically
   (game closed)` (or `(app started)`, `(game updated)`), or why it did not apply.
3. **Only while the app runs.** Minimised or in the tray counts: while something waits on the
   game the app reads the status every 5 seconds even when its window is hidden (with "Always"
   on and nothing waiting, every 60 seconds). With the app closed nothing happens here; the
   launch hooks are the way for that (see "With the app closed" below).

## Decisions

- **The queue is in memory only.** An app restart forgets it. Remembering it would mean an apply
  could start minutes or days later at app start, for a click the person no longer remembers; the
  "Always" setting is the remembered form (it is checked at app start). Cheap, but not safe
  enough to be worth it.
- **One apply at a time.** The app's `busy` flag covers both: while an apply (by hand or by
  itself) runs, nothing else starts; what is due waits for the next status read (and still
  shows as queued, cancellable). Any writing action by hand on a channel (Apply, Remove, Undo,
  Restore: `write()` with a target) drops its queue, anything due for it and a game exit or
  update still settling (the click wins: nothing automatic runs right after it over what the
  person did). The backend's channel lock still guards against another process (the CLI, a
  launch hook).
- **One attempt per app run.** The tried attempt keys are in memory, so with "Always" on, a
  persistently failing apply (a broken `profile.toml`, a full disk) is tried once more at each
  app start, with its message and Activity line. Not a loop; and an app start is a moment the
  person is there to see it. Storing the keys would make a fixed cause (disk freed) wait for an
  unrelated change. The words say "while the app runs" (Settings, user guide, Activity).
- **Skipped is not an attempt; failed is.** `ApplyQueue.settled(key, result)`: `skipped`, or an
  apply that never started (another write began first), forgets the key; `failed`,
  `needs-decision`, an error and success keep it.
- **WHERE TO GET left for later.** An apply that succeeds but leaves only the `where to get`
  stale reason (the datasets not ready) would make a new key at every success (the last apply's
  time) and re-apply with a backup at every close. When that is the only reason, the attempt
  key leaves out the last apply's time: one more try per change set. The hooks use `if_stale`
  for this; the app keeps the button's options unchanged.
- **Change set.** The overview now carries `change_key` per channel
  (`starorg_core::apply::change_key`: a short hash of the game files' fingerprint, the profile,
  patches, edits, owned blueprints, ship names and the generator version). The attempt key is the
  channel, the build and `Data.p4k` time, that change key, the stale reasons and the last apply's
  time. Without a change key (the TS mock) the stale reasons and the last apply stand in.
- **Activity line.** `ApplyRequest.auto` (`game-closed | app-start | game-updated`, missing = a
  click) makes the backend add one line after the usual apply line, with no job, so the Backups
  timeline (which reads the apply line) does not show a second apply.
- **Launcher patching.** The overview cannot tell that the launcher is installing; the apply's own
  guards can (pipeline in the launcher log, `Data.p4k` changing) and skip with a reason. For a
  game update the app also waits until the game files stop changing; a skip because the launcher
  was still busy does not use the attempt (see above), so the next trigger tries again.

## Code

- State machine: `app/src/lib/applyQueue.ts` (pure: `ApplyQueue`, plus the store's glue
  `feedQueue`, `queueRefusal`, `queuedToast`, `notDoneTail`), tests `app/tests/applyqueue.test.ts`.
- Store: `app/src/lib/stores/app.svelte.ts` (`stepQueue` on every status read, `toggleQueue`,
  `autoRun`, `watchStatus` polling while hidden).
- UI: `AppHeader.svelte`, `ApplyButton.svelte` (`tone="warning"`, `pressed`), Home's running box
  (`lib/home.ts`), Backups' `NowCard.svelte`, `FooterBar.svelte`, `CommandPalette.svelte`, Settings
  `GameCategory.svelte` + `lib/settings.ts` search entry.
- Contract: `Settings.auto_apply`, `ApplyRequest.auto`, `ChannelSummary.change_key`,
  `AutoApply::activity`, `note_auto_apply` (`AutoApplyNote`, `AutoApply::note`: the Activity
  line of an automatic apply that did not run) (Rust types, real and mock backends, TS mock). Tests: contract
  `automatic_apply_waits_for_the_game_and_says_why_it_ran` (the mock's running flag),
  `auto_apply_words_say_what_happened`, real backend
  `change_key_follows_the_settings_and_an_automatic_apply_says_so`, core
  `change_key_follows_the_game_files_and_the_settings_only`.
- Renders: `app/scripts/render-apply-queue.cjs` (header in each state, dark and light; Activity).

## With the app closed (report, not built)

The launch hooks already do most of it on Linux with LUG Helper: `hook postexit` (the
`sc-postexit.sh` block) runs when the game exits and applies every set-up channel with
`if_stale` (the same guards, backups and channel lock as the app), within a time budget; what it
leaves (WHERE TO GET lines, a new build's game data) goes to the detached `hook background` job,
which re-applies stale channels with no budget, at the lowest priority, and stops the moment the
game starts. So with hooks installed, "Always apply when needed" with the app closed is already
the behaviour after an exit, except:

- **Only stale channels**, never a one-time "Apply when game closes" for a channel that is not
  stale (not applied, another tool): it would need the queue on disk (a small file in the app's
  data folder, written by the app, read and removed by `hook postexit`), with the same "used up
  whatever happens" rule.
- **It always runs**, it does not follow the app's switch: making the hooks honour "Always apply
  automatically" would need the setting in `config.toml` (shared with the CLI, like the sync
  switches) instead of the app-only `app.json`, and `hook postexit` reading it (installed hooks
  would then do nothing on exit with the switch off, so the hooks card must say so).
- **No one-attempt rule**: a failing apply is tried again at every exit and launch. It would need
  the attempt key stored (`change_key` is ready for that).
- **Windows has no hooks**: there is no launcher script to hook into. Doing it with the app closed
  would need a resident helper (a scheduled task or a small tray process) watching for the game
  process to exit; that is a new background component, not a change to the hooks.
- A game update with the game closed and the app closed is only caught at the next launch
  (`hook prelaunch`) or the next app start.
- **Both active** (hooks installed and "Always" on, app running): both act at a game exit. The
  channel lock serialises them; the app's attempt may come back `skipped` (lock held past its
  20 s wait during a long extraction) with a warning message. That skip is not an attempt, so
  the next trigger tries again; usually the hook has applied by then and the channel is no
  longer stale.

## Checks

- `cargo test` (core, app), `npm test`, `npm run check`, the renders above (dark and light).
- Owner, on a real install: queue while playing and quit; check Activity and the toast. With
  "Always" on: change a setting while playing, quit, see one automatic apply; let the launcher
  patch with the app open and see one apply after it finished. Turn the switch off: nothing
  automatic.
- Owner: the same with the window closed to the tray (hidden, not destroyed): the 5 s timer in
  a hidden WebView2 (Windows) or WebKitGTK (Linux) window may be throttled or suspended; not
  tested. If it is, the apply runs late (at the next timer tick or when the window shows).
- The app-start check runs at the first status read with the settings known; while the setup
  wizard is open nothing automatic runs, so it runs right after the wizard closes.
