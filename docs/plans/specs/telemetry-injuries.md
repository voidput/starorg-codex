---
title: "Live telemetry: injuries from Game.log"
tags: [docs, plans, specs]
status: active
updated: 2026-12-26
---

# Live telemetry: injuries from Game.log

The game's HUD writes a notice into `Game.log` for each injury. Until now the reader dropped it
(`classify_zone` returned `None`). This adds a parser, a per-body-part state, an event, three
alert rules, three `game.log.*` signals and a compact line in the Vitals panel and the cockpit.
Branch `feat/injury-from-gamelog`, cut from `local/2.2`.

Line shapes were confirmed read-only against the owner's own logs (`Game.log` and
`logbackups/` of LIVE, HOTFIX and PTU, 509 files) on 2026-12-26. No real line, name or id is in
the repo: tests and the mock use the notice text only, with fake toast ids.

## 1. Source

```
<ts> [Notice] <SHUDEvent_OnNotification> Added notification "<Severity> Injury Detected - <Part> - Tier <n> Treatment Required : " [<toast id>] to queue. New queue size: 1, MissionId: [...], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]
```

- 100 such lines in 29 files. Every one has exactly this spacing, capitalisation and the
  trailing ` : `. Severities `Minor`, `Moderate`, `Severe`; parts `Head`, `Torso`, `Left arm`,
  `Right arm`, `Left leg`, `Right leg`. The tier always goes with the severity: minor 3,
  moderate 2, severe 1.
- Builds (FileVersion, lines): HOTFIX 4.10 changelists 12545750 and 12572603 (25), 4.10.193 (54),
  4.10.196 (6), 4.10.197 (6), 4.10.201 (4), PTU 5.0.202 (1), LIVE 5.0.205 (4). None in a
  4.10.200 log. sc-telemetry's catalogue says "none in 4.10.200 or 4.10.201"; the owner's newer
  logs (2026-11-21 to 2026-12-11) do have it in 4.10.201, and 5.0.205 has it too. A build may
  drop it: silence never means "not injured".
- The same text is repeated by an indented line and an `<UpdateNotificationItem>` line; only
  the `Added notification` line is read, so one notice is one event.
- `<MED BED HEAL> Actor: <handle> (...) | ... -> Perform surgery event Success, med bed name: <bed>,
  vehicle name: <vehicle|none>, head: <bool> torso: <bool> leftArm: <bool> rightArm: <bool>
  leftLeg: <bool> rightLeg: <bool>`: 20 lines after a notice, all in 4.10.197 or older; gone
  since. Read when present (the parts marked `true`); the actor, bed and vehicle are never read.
- `Standby, Local Emergency Services Are En Route` (a HUD notice): your own death, seen to
  4.10.201 and on LIVE 5.0.205.

## 2. Parser

`gamelog/injuries.rs` `parse_notice(text)`: case ignored, any spacing around the dashes (also
en and em dashes), the trailing colon optional, the tier any one digit or missing. The severity
is one word, the part up to 24 characters of letters, digits and spaces. A severity or part it
does not know is kept as text (`Severity::Other`, `Part::Other`), never dropped. Checked before
the refinery and zone classifiers, so it never touches zone or armistice state.

## 3. State and clearing

`Injuries`: one row per body part (an unknown part has a row per its own words): latest
severity and tier, first and last notice time (log time). The same notice for a part updates
that row; it is news (an event) only when the part was not shown, the severity or tier changed,
or the last notice was more than 60 s ago.

Cleared by:

- a `MED BED HEAL` line: the parts it marks `true`;
- your own death (the Emergency Services notice) and any spawn or respawn line
  (`[CSessionManager::OnClientSpawned] Spawned!`);
- back at the menu (session leave), a new launch (`Log started`), a new Game.log (rotation,
  truncation). A shard change keeps them: the body goes with you.

**Age-out: 30 minutes after the last notice for that part** (`INJURY_MAX_MS`, by log time).
Nothing in a current build says "healed" (a med pen, or a bed after 4.10.197, writes no line).
From the owner's logs: of the 90 notices a later line resolved, a med bed treated them within
22 s to 22 min (median 8 min, longest 1329 s) and a respawn followed within 9 s to 25 min
(median 45 s, longest 1508 s); the same part was reported again 19 s to 13 min later (8 times).
30 minutes is past every resolved case. Every row carries its time, and the UI says "last
reported N min ago", never "current".

## 4. Wire

| Piece | Where |
|---|---|
| `EventKind::Injury`, `EventData::Injury { severity, part, part_text, tier }`; detail `Severe injury: torso. Tier 1 treatment` | `gamelog/mod.rs`, `signals.rs` `apply` |
| `SignalsView.injuries: [InjuryView { part, part_text, severity, severity_text, tier, first_ms, last_ms }]`, worst first (severe, moderate, other, minor; then tier, then newest) | `gamelog/injuries.rs`, `signals.rs` `view`; reaches the app's own windows in the Game.log view like the rest of `SignalsView` |
| `LogNow.injuries` (count, worst, text) | `gamelog/marks.rs`, `GameLog::log_now` |
| Signals `game.log.injuries` (text 64, `TORSO T1 · L ARM T3`, words from a fixed list: a part the app does not know reads `OTHER`), `.count`, `.worst` (`none`, `minor`, `other`, `moderate`, `severe`); `N/A` once the game is gone | `publish::LogSignals`; catalogue version 5 |
| Alerts `alert.injury_severe`, `.injury_moderate`, `.injury_minor` (pulses) | catalogue version 5 |
| Bridge event fields `severity`, `part`, `tier` (never the notice's words) | `app/src-tauri/src/telemetry_hub.rs` `log_event_parts` |
| LAN view: the three `game.log.injuries*` signals and the alert pulses, like the vitals | `app/src-tauri/src/lan/screens.rs` |
| Overlay words: "Severe injury", "Moderate injury", "Minor injury" (no part) | `app/src-tauri/src/overlay/alert_text.rs` |

Privacy class: the player's own body, like the vitals: allowed where the vitals are. **Not in
the relay** (the relay protocol is fixed and `crates/starorg-relay` is unchanged) and nothing is
written to disk.

Catalogue version 5 is also used by `feat/nav-live` (`nav.*` signals): whichever merges second
must renumber its block to 6 and regenerate the golden file.

## 5. Alerts

| Rule | Event | Severity | Cooldown | Default |
|---|---|---|---|---|
| `injury_severe` | `injury` with severity `severe` | critical | 5 s | on |
| `injury_moderate` | `injury` with severity `moderate` | warn | 5 s | on |
| `injury_minor` | `injury` with severity `minor` | info | 5 s | off |

Message `{detail}` ("Severe injury: torso. Tier 1 treatment"), speech "Severe injury, {part_text}"
(`part_text` is a new template field), sound by severity. Same sound and voice path as every
rule: no pack has a recorded line for them, so the computer's voice says them or the severity
tone plays. A notice read from the start of an old log is past the 30 s event age and fires
nothing. A severity the app does not know fires no rule.

## 6. UI

- **Vitals** panel (designer built-in, all three shapes): while `game.log.injuries.count` is
  above 0, the gauges give up a row to an injury line: the worst severity as a word with its
  tone (**Severe** danger, **Moderate** and an unknown word (**Injured**) warn, **Minor** plain) and the parts
  (`TORSO T1 · L ARM T3`). Without injuries the panel is as before.
- **Cockpit** on foot, under Food and Drink: *Injuries* with each part, tier and severity word
  (severe in the danger colour, moderate in the warn colour), and "Last reported N min ago, from
  Game.log". Nothing when there are none.

## 7. ACTOR_DOWNED (checked, unchanged)

The frame's `events.events[].type` `GAME_EVENT_TYPE_ACTOR_DOWNED` is carried end to end:
`context::FrameEvents::push` (type names only, a repeat on the next frames is not new) feeds the
context tracker (a fast commit), the alert engine (`EventInput::frame` -> rule `you_down`,
critical) and the relay host's `LifeTracker` (`Life::Downed`; dead wins in the same frame;
cleared by health above 0, a spawn or respawn from the frame or Game.log, 60 s without an actor,
the end of the stream) -> `actor.life {state: "downed", age_s}` with See my team on -> the
relay allowlist -> `team.rs` `Life::Downed` -> "INCAPACITATED" on the team card. No gap. Not
seen in a frame of a current build yet; the app's own cockpit does not show your own life state
(not asked for).

## 8. For testers

With **Live telemetry** and **Read Game.log events** on, get hurt in the game (a fall from a
few metres, a fight). Within a second the Vitals panel and the cockpit show the hurt body part,
its treatment tier and how bad it is, and a severe or moderate injury toasts and speaks ("Severe
injury, torso"). Minor injuries stay quiet unless you switch their rule on under **Alerts >
Rules**. Respawning, the main menu or closing the game clears the line; after a med bed or a
med pen the line stays until 30 minutes after the last notice, because the game does not log a
treatment. Some game builds write no injury notice at all: then nothing shows, which does not
mean you are unhurt.
