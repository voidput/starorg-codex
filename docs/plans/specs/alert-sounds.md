---
title: "Alert sounds: per-alert choice, volumes, own files and Game.log event sounds"
tags: [docs, plans, specs]
status: active
updated: 2026-12-25
---

# Alert sounds: per-alert choice, volumes, own files and Game.log event sounds

Tracking issue: [#114](https://github.com/voidput/starorg-codex/issues/114). Branch `feat/alert-sounds`, cut from
`origin/dev` `1ff5269`. Owner request: "make both remote lan and app have configurable sound
notifications". The first stage was the **app (PC) side and a reusable engine**; the paired LAN
device came after it ([Paired devices](#paired-devices-built)).

## Scope

Live telemetry notifications already offer Off / In app / In app + sound, with one tone per
severity and one "Spoken callouts" switch. This change keeps that choice and replaces the
switch with a **Sounds** part (Settings -> Advanced -> Live telemetry -> Notifications, shown
with In app + sound):

1. **What plays, per alert.** Each choice is one of: *Silent*, a *built-in tone*, *Spoken
   callout*, *tone then spoken*, or *one of your own sounds*. Each severity has a default; a
   rule's own choice (on its row under Rules) overrides it; the row's **Default** removes both
   the rule's threshold/cooldown changes and its own sound. **Test** plays exactly what the
   alert would play (same resolution, same volumes; a test while muted says why it was silent).
2. **Volumes and quiet.** Volume (master), Tones and own sounds, Spoken callouts (0-100 %, of
   the master). **Mute** (also a quick button on the Live telemetry page and the display
   window bar) and **Critical alerts only**. Both silence sound only: toasts and the Alerts
   panel are unchanged. Output runs through a limiter (a WebAudio compressor in front of the
   speakers) so nothing clips; one alert plays at a time and a critical one cuts in; `missile_incoming` cuts off anything,
   a critical too, and goes first (`CUTS_IN`). The queue
   holds the next alert back for the sound's real length (an own file's decoded length, not a
   guess), and `stopAll` (Mute, a critical cutting in) stops every source still sounding, a
   file still loading or decoding (it never starts) and a callout still waiting for its turn.
   The quick Mute is its own command (`telemetry_alerts_mute`): it changes that switch alone,
   from what is saved, so a window's older copy of the settings never overwrites a newer edit.
3. **Own sound files.** WAV, Ogg (Vorbis or Opus) or MP3, picked with the app's own file
   dialog (the Rust side opens it; the webview never sees a path). Each file is checked and
   copied into the app's data folder; only that copy is ever played.
4. **Game.log event sounds.** The Game.log event kinds that no alert rule watches can each have
   a sound; all are silent until picked.
5. **Display window.** "Play sounds in the display window": while it is on and the display
   window is open, the display plays alert sounds and the main window is silent.

## Resolution (Rust is authoritative)

`starorg-core/src/telemetry/sounds.rs` holds `SoundChoice`, `SoundSettings` and the resolution:
`plan_rule(id, severity, has_tone, callout, text)` and `plan_event(kind, text)` return a
`SoundPlan { tone, speech, file, fallback_tone, voice }` (`voice`: a voice pack's recorded line,
below). The app's alert hub puts that plan on each
alert it delivers (`Alert.plan`); `sound`/`speech` mirror it for older readers.

- No choice of its own: the severity default. A rule the rules file gives no tone
  (`session_join`, `session_hub_up`, `session_queue`) stays silent under a default, exactly as
  before; it plays only with a choice of its own.
- *Spoken* under a severity default speaks the rule's own callout (silent when it has none, as
  before). A rule's own *Spoken* or *tone + spoken* choice falls back to the toast text, so
  picking it always speaks.
- *Own sound*: `file` is the library id and `fallback_tone` the severity tone; if the file
  cannot be read or decoded, the fallback plays and the Sounds part shows a note.
- The webview has a pure mirror (`app/src/lib/soundPlan.ts`). Both sides run the shared cases
  in `fixtures/alert-sound-plans.json`; a change on one side without the other fails a test.

Playback (`app/src/lib/alertSound.ts`) takes a plan, the severity and this device's playback
prefs (`playbackSteps`), never config: so a paired device can feed it the PC's plan with its
own prefs. File bytes come through an injectable loader (`setFileLoader`), the app's loader
being the narrow command below.

### Built-in tones

Ten, all generated in code (no audio file; the voice packs are the only bundled audio): `info`, `warn`, `critical` (the three that were
there, unchanged), `chime`, `ping`, `rise`, `fall`, `pulse`, `knock`, `siren`. Each is under
0.8 s; no two share a shape (a test checks).

### Migration

Old `config.toml` files have `telemetry_notifications` and maybe `telemetry_speech = true`.
With no sound keys, the defaults are each severity's own tone, or *tone then spoken* when
`telemetry_speech` was true: what played before is what plays now (a test proves it rule by
rule). The next save writes the new keys only where they differ from the defaults and removes
`telemetry_speech`.

### Config keys (`[experimental]`, a default is no key)

| Key | Values | Default |
|---|---|---|
| `telemetry_sound_info` / `_warn` / `_critical` | `silent`, `speech`, `tone:<id>`, `tone_speech:<id>`, `file:<id>` | `tone:<severity>` |
| `telemetry_sound_volume` / `_tone_volume` / `_speech_volume` | 0-100 | 100 |
| `telemetry_sound_muted`, `telemetry_sound_critical_only`, `telemetry_sound_display` | bool | false |
| `telemetry_sound_voice` | `system`, a voice pack id, or an installed content pack's id (v2-content-packs.md) | none: `DEFAULT_VOICE` |
| `[experimental.telemetry_rule_sounds]` | rule id = choice, also `voice:<pack>` and `tone_voice:<tone>:<pack>` | none |
| `[experimental.telemetry_event_sounds]` | event kind = choice (silent is no entry) | none |
| `telemetry_stream_sound_info` / `_warn` / `_critical`, `telemetry_stream_voice` | as the keys without `stream` | none: follows this PC |
| `[experimental.telemetry_stream_rule_sounds]` | rule id = choice, or `default` (the stream's severity sound) | none: follows this PC |

Any choice may also be `pack:<pack>:<sound>`, a content pack's sound
([v2-content-packs.md](v2-content-packs.md), "Built so far", step 2): it plays while the pack is
installed with sounds on and plays the default otherwise.

Unknown rule ids, event kinds, tones, file ids not in the library, and volumes above 100 are
refused whole on save. A rule removed from the rules file keeps its key harmlessly.

## Voice packs (1.13.0)

Owner request: recorded callouts instead of the computer's speech voice. A **Callout voice**
picker (Sounds part, and one select in the Live telemetry page's quick settings): *This
computer's voice* on top, then the bundled packs grouped by category (**Normal male**,
**Normal female**, **Funny**, **Rude**), each pack marked *explicit language* when it is, and a
**Test** that plays a line the chosen pack really has (its missile stage 3 when it has one).

- **Format (one in the repo).** `app/src/assets/voice/<id>/`: `pack.json` (`name`, `author`,
  `kind: "voice"`, `category`: male | female | funny | rude, `explicit` (default false),
  optional `voice`: the voice's own name for the credits), `LINES.md` (a table of rule id and
  spoken line) and one `<rule id>.ogg` per **Codex alert rule id** it covers. A pack may cover
  only some rules. `scripts/voice_packs.py index` writes `index.json` from the folders (both the
  webview and Rust read it; `voice::tests::the_index_matches_the_pack_folders` fails when it is
  stale, and `scripts/voice_packs.py index --check` says the same). Adding a pack: drop the
  folder in, run `index`, commit. `import SRC ID --category C [--explicit] [--legacy]` copies a
  folder in; `--legacy` renames an older pack's files from its own alert ids to Codex rule ids
  (`LEGACY_IDS` in the script, the only id table) and leaves out lines with no true Codex rule.
- **Bundled packs.** Ten, all Ogg Vorbis 48 kHz mono, generated with ElevenLabs voices.
  Nine have a line for each of the 44 rules with a spoken callout; Sedona (female, by the
  owner) has ten: `missile_locked`, `missile_incoming`, `hull_critical`, `health_low`,
  `shield_emitters_lost`, `hit_warning`, `oxygen_low`, `proximity_warning`, `hydrogen_low`,
  `qt_arrived`, 0.22 MB. Its older `qt_ready` line has no
  Codex rule; its `pull_up` and `heart_rate_high` lines are not shipped either (the rules came in 2.0; no pack has a line for them, so the computer's voice says them, or the severity tone plays); the rest of Sedona waits until its ElevenLabs voice is
  confirmed (pack.json names only "Sedona"). The Butler, Pirate Captain and Surfer Dude
  (funny, by the owner) started with the same ten and got the other 34 in their own style
  (1.13.0): The Butler 1.78 MB, 2.3-4.5 s a line; Pirate Captain 1.60 MB, 2.0-4.1 s; Surfer
  Dude 1.48 MB, 2.0-3.7 s. Vincent (male), Jessica (female), Panicky Gremlin (funny) and Angry
  Al (rude, explicit): 5.09 MB together. Vincent and Jessica share one plain cockpit script
  (1.0-2.5 s a line); the gremlin and Al have their own (at most about 5 s), the key word
  (hull, oxygen, missile) first. `boost_low` and `hydrogen_low` speak a percentage in the
  system voice; every pack's lines for them are fixed ("Boost low.", "Hydrogen low.") with no
  number. Santa (funny), by the owner: 1.55 MB, 1.9-4.1 s a line, Christmas jokes around the
  alert ("Ho ho no! Missile lock!"). Santa is a plain pack: it is not tied to a season and is
  never picked for you. Narrator (funny), by the owner: movie-trailer narration about "him"
  ("Little did he know, he had been locked."), 1.82 MB, 2.6-4.8 s a line and 5.5 s for
  `missile_incoming`. `qt_available` (the 44th rule with a callout, added after the first
  recordings) was recorded for all nine full packs in 1.13.0. Staged rules escalate by ear in
  every pack: missile lock, locked, inbound; low, then critical or empty. All voice assets:
  13.6 MB.
- **Loudness.** Every bundled line is trimmed (about 40 ms before, 120 ms after the words) and
  normalised to integrated -14 LUFS with true peak at or below -1 dBFS (gain, a 4x-oversampled
  limiter, then Vorbis q5, measured again after encoding). The four older packs were
  re-encoded once from their files to the same target, so no pack is quieter than another at
  the same **Spoken callouts** volume. A new pack meets the same target.
- **Default.** `DEFAULT_VOICE` (`starorg-core/src/telemetry/voice.rs`, mirrored in
  `app/src/lib/voicePacks.ts`; a test keeps them equal) for new installs and everyone with no
  saved voice: *This computer's voice* (`system`), so nobody's callouts change on update and
  every pack is opt-in (owner decision for 1.13.0). The setting is `Option`: `None` follows the constant, a pick (even of the same
  pack, or of *This computer's voice*) is saved and never overridden. An explicit pack is never
  the default (tested) and never chosen for the user. A saved pack that is no longer bundled
  reads as the default.
- **Resolution (Rust).** `plan_rule`: when the plan speaks and the voice is a pack with a line
  for the rule, `plan.voice = { pack, rule }`; `speech` stays filled. **No line in the pack:**
  this computer's voice speaks the words, exactly as without packs (the tone part of a "tone
  then spoken" choice is unchanged). Chosen over "play the severity tone" so that no alert loses
  its words; a pack that covers the common alerts in a recorded voice and the rest in the
  system voice is still better than tones alone. Game.log event sounds have no lines: system
  voice.
- **Playback.** The speech step carries the line; `alertSound.ts` fetches the bundled file
  (`voiceAssets.ts`: `import.meta.glob` URLs, set with `setVoiceUrl`), decodes it into the same
  small cache as own files, plays it through the limiter at `VOICE_GAIN` x the **Spoken
  callouts** volume, after the tone, never past `MAX_FILE_MS`; `stopAll` stops it like any
  source. A line that cannot load or decode is spoken by this computer's voice instead. The
  queue holds the next alert back for the line's real end (`Played.voiceEndMs`).
- **Where it plays.** The main window and the display window (same bundle). The LAN view page
  imports `voiceAssets.ts` too, so the `.ogg` files are assets of the remote entry in Vite's
  manifest and LAN view serves them by exact route like its other files; its page plays the
  line the PC's plan names. The overlay plays no sound. The app's CSP allows `connect-src
  'self'` for this (its own bundled files only).
- **A rule's own recorded voice (after 1.13.0).** Owner request: pick, per rule, which pack
  speaks it, without depending on the one Callout voice (a partial pack such as Sedona
  left the other alerts to a speech engine the PC did not have, so they were silent). Two more
  choices, a rule's own only: `voice:<pack>` (that pack's line alone, like *Spoken*) and
  `tone_voice:<tone>:<pack>` (a tone, then the line, like *tone + spoken*); serde
  `{ kind: "voice", pack }` and `{ kind: "tone_voice", tone, pack }`. The rule's **Sound** menu
  lists them under **Recorded voice: <category>** (only the packs with a line for that rule,
  in the Callout voice picker's groups and order, *explicit language* marked) and one group
  **<tone>, then recorded voice** with each of those packs after one tone: the tone the rule
  plays now (its own choice's, else its default's, else its severity's), so the menu grows by
  at most twice the packs, not tones x packs. A saved pair with another tone stays shown.
  `plan_rule` names the pack's line whatever `telemetry_sound_voice` is; with no callout and
  no toast text the line's own words fill `speech`. **Degrades, never an error:** the pack id
  only has to be well formed (`valid_rule_id`, not `system`), so a pack that is gone, or has no
  line for the rule, is kept in config and passed over: the rule's default plays (the menu
  shows it as *no line for this alert: plays the default*). On a severity or an event the
  choice is refused on save (`a recorded voice is chosen per rule`) and read from config as the
  default. **Test** is the real alert path (`telemetry_alert_test` -> the same plan), so it
  plays exactly that.
- **No silent alert (after 1.13.0).** `playbackSteps` gives a speech step with no tone or file
  before it a `fallback` (the plan's `fallback_tone`, the severity's) at `TONE_GAIN` x the
  **Spoken callouts** volume; `playSteps` plays it when neither the line nor this computer's
  voice can speak (`Played.toneInstead`). The Sounds part shows a hint computed from the real
  plans (`toneInstead` in `soundPlan.ts`: enabled rules whose plan speaks without a line), for
  example "Sedona has no line for 34 alerts and this computer has no speech voice: those
  play a tone instead." The rules view carries each rule's callout (`speech`) for that count.
  Main window, display window and LAN view page all play through `playbackSteps`/`playSteps`,
  so all three follow both changes; the overlay plays nothing.
- **Licence.** Origin only: "Voice lines generated with ElevenLabs voices (...)" in About ->
  Credits and in THIRD_PARTY_NOTICES.md (`scripts/gen-notices.sh`). The owner generated the
  lines on a paid ElevenLabs plan and cleared them for shipping in 1.13.0.

### Adding a voice pack

Packs are bundled with the app only (the index is compiled into both the Rust side and the
webview); a user cannot add one at run time.

1. **Write the lines.** One per rule id in `crates/starorg-telemetry/data/alerts.default.json`
   that has a `speech` (the rules without one never speak). Short: an alert callout, ideally
   under 4 s, `check` flags over 5 s; the key word (missile, hull, oxygen) early. Cover the three
   missile stages (`missile_lock` someone is locking, `missile_locked` locked, `missile_incoming`
   fired) with lines that say which stage. Never a number or other live value: a rule whose
   callout carries one (`boost_low`, `hydrogen_low`: `{pct_words}`) gets a fixed line ("Boost
   low."). A rule left out is spoken by this computer's voice.
2. **Record** one file per line, named `<rule id>.mp3|wav|ogg|flac`, in a folder with the words
   in `LINES.md` (the table of the bundled packs) or `lines.tsv` (`rule id<TAB>line`).
3. **Build:** `python3 scripts/voice_packs.py build SRC ID --name "Name" --category
   male|female|funny|rude --author "..." --voice "..." [--explicit]`. It stops on a file with no
   rule, lists rules without a line, trims, normalises to -14 LUFS with true peak at or below
   -1 dBFS, encodes Ogg Vorbis q5 48 kHz mono, writes `pack.json` and `LINES.md` and runs
   `index`. Needs ffmpeg.
4. **Check:** `python3 scripts/voice_packs.py check ID` (duration, loudness and peak per clip),
   then listen to every clip.
5. **Credit and ship:** `scripts/gen-notices.sh` (the voice goes into THIRD_PARTY_NOTICES.md and
   About -> Credits from `pack.json`), add the pack to the lists in this section and the user
   guide, update `app/tests/voicepacks.test.ts` (the picker's group order), run the gates and
   commit the folder with `index.json`.

Rules: only voices whose licence allows shipping the recordings in the app, with `--author`
and `--voice` naming who made them and with what; `--explicit` for any strong language (the
pack is marked in the picker, is never the default and is never picked for the user); a new
pack never becomes `DEFAULT_VOICE` without the owner's decision.

## Own sound library

`starorg-core/src/telemetry/sound_library.rs`; folder `<data>/telemetry/sounds/` (storage area
"Live telemetry alert sounds", not part of the cache, listed in Storage).

- **Caps:** 2 MiB per file, 10 s, 32 files, names up to 60 characters.
- **Checks:** the format is sniffed from the bytes (RIFF/WAVE, OggS with Vorbis or Opus,
  MP3 frames after an optional ID3v2 tag), never from the extension; the length is read the
  way a decoder reads it: WAV from the data size over sample rate and block size (PCM, float
  or extensible only; a byte rate that disagrees is refused), Ogg from the last page's granule
  (positions that go back are refused; the arithmetic is 128-bit, so a made-up granule
  neither panics nor wraps), MP3 by counting every frame, back to back to the end of the file
  (an ID3v1 tag may close it; any gap is refused, since a decoder would skip it and find more
  frames). A length of 0 is refused. Anything else is refused with a plain reason.
- **The decoded length binds.** Headers are a first check: an Ogg stream's granules can say
  anything. The webview refuses a decoded sound longer than 10 s (+0.5 s decoder slack; its
  tone plays instead, with the note) and stops every own sound at 10 s anyway. Not verified:
  a hostile Ogg of many minutes would still be decoded once (memory for that one decode)
  before it is refused; it is never cached or played.
- **Concurrency.** Import, rename and delete hold one lock around reading and writing
  `library.json`, so two at once never lose an entry. Import opens regular files only (a pipe
  picked in the dialog is refused, not waited on). The app log records an import's size and
  length, never its name (a file name may carry a person's name).
- **Id:** the first 16 hex characters of the SHA-256; the same file twice is refused. The
  index (`library.json`) keeps name, format, size, length and checksum; the checksum is checked
  again on every read.
- **Rename / delete.** Deleting a sound also removes every choice that names it (they go back
  to their default) and saves.
- **The one way bytes reach the webview:** `telemetry_sound_data { id }` returns base64 bytes
  and the MIME type for a library id only (`[0-9a-f]{16}` and present in the index); a path,
  a name or anything else is not found. Game files are never played.

**Formats in the webviews (not verified on real machines here):** WebView2 (Chromium) decodes
WAV, Ogg Vorbis, Ogg Opus and MP3 with `decodeAudioData`. WebKitGTK decodes through
GStreamer: it needs the base and good plugin sets (`gst-plugins-good`; MP3 needs `mpg123` or
`gst-libav` on some distributions). [linux.md](../../linux.md) already notes that the AppImage
cannot play sounds. A file that does not decode plays its severity tone instead.

## Game.log event sounds

Also offered, since catalogue version 3: contracts and blueprints, armistice and monitored space,
jurisdiction, ATC and the eight log watches (`EventInput::from_mark`).

Offered for every Game.log event kind that **no alert rule watches** (`EVENT_SOUND_KINDS`; a
test fails when a new kind is added without a decision): game started (`log_started`), back at
the main menu (`session_leave`), loading screen closed (`session_system`), disconnected
(`session_disconnect`), a ship nearby (`nearby_ship`), quantum route set (`qt_route`), vehicle
released (`vehicle_released`), vehicle destroyed (`vehicle_destroyed`), spawned (`spawned`),
respawned (`respawned`). Kinds a rule watches (refinery done, quantum arrival, joins, deaths,
...) sound through that rule only, so nothing plays twice. Mission accepted/completed/failed
are not events today (the Missions view is state); they are not offered.

Guards: only with a chosen sound and Notifications not Off (the PC plays it with In app + sound); an event older than 30 s plays nothing
(the stream's start and a Game.log read from its start replay old lines), and neither does a
line without a time (its age is unknown; stricter than the event rules' guard); one kind at
most once a second. They travel as `sound_only` alerts (`event:<kind>`) through the existing alert path,
so no sink changes: they are never toasted, listed in the Alerts panel or served by the bridge
(the relay does not carry alerts).

## Who plays (single owner)

`playsHere(displaySetting, inDisplay, displayOpen, displayAudio)` (over `soundOwner`): the
**display window** when "Play sounds in the display window" is on, the display window is open
and its audio runs; otherwise the **main window**. Never both. The display writes whether its
audio runs to localStorage (`starorg.telemetry.display.audio`; also '0' as it closes when its
`pagehide` runs, which a crash skips, though a closed display never owns the sound anyway) and
the main window reads it when an alert comes, so a display opened with the game and never
tapped hands its sounds to the main window instead of dropping them (unknown: the display, as
before). A display that lets an alert go this way tries to resume its audio, so it takes the
next one back once its sound runs. The main window follows the display's open state
(the existing display events). Both windows read the alert settings again the moment either
changes them: `telemetry_alerts_configure`, `telemetry_alerts_mute` and
`telemetry_sound_delete` emit `telemetry-alerts` (payload: the window label), so the owner and
Mute agree at once; there is no polling. Before the settings are read the main window plays
(full volume, the plan the alert carries). Toasts stay in the main window always. This adds no
background work: alerts are still checked only while a stream runs, and the event costs
nothing while nothing changes.

The display's audio starts only after a tap (browsers). While the display owns playback and
its audio has not started, its bar shows **Tap to turn on sound** in place of Mute, so alerts
are never silently lost without a visible reason.

## Stream sounds

The stream overlay plays the PC's choices until one is set apart for it
(`SoundSettings::stream`, `for_stream`; one set for all overlays). `deliver` makes two plans
per alert: `plan` for the windows, `stream_plan` for the overlay (`HubAlert::plan`), never
serialized. **Change sounds for** in the alert settings picks what an edit changes
(`app/src/lib/streamSounds.ts` `applyScope`):

- **Both:** the PC's choice; what was set apart stays, marked "Different on stream".
- **My sounds:** the PC's choice; what the stream played is pinned first.
- **Stream:** the stream's choice only.

A choice equal on both sides is linked again; **Link again** and **Use my sounds for all** do it
by hand. Volume, Mute, Critical only and Game.log event sounds are the PC's alone. Own files,
sounds and voices from added packs, and the computer's voice play as a tone on stream, so Stream
does not offer the first two. **Test** under Stream plays in the open overlays
(`overlay_test_alert` with `rule`).

## UI

Native inputs only (select, range, switch, buttons): keyboard and screen readers work; 44 px
targets on touch screens (`pointer: coarse`) and in the display bar; light and dark checked
with the render scripts (`render-screens.cjs settings-telemetry-sounds`,
`render-display.cjs sound` and `main`). The quick Mute button's name says what it does
(**Mute sounds** / **Unmute sounds**, icon for the state, no `aria-pressed` on top of a
changing name); every select, Test and Default is 44 px under `pointer: coarse`.

## Paired devices (built)

What a paired LAN device adds to this ([telemetry-lan-view.md](telemetry-lan-view.md) has the
pairing, the signed requests and the threat model; `app/src-tauri/src/lan/sounds.rs`,
`app/src/lib/remote/sound.ts`, `RemoteSound.svelte`):

1. **Own sound files.** `POST /api/c/alert_sound` with `{"id"}`, signed like every other
   request; the answer is the bytes with the library's media type, and feeds the device's
   `setFileLoader`. The id is in the body, so in no URL. Served only when the device is paired
   (else `401`), Notifications is not Off and one of the PC's own severity, rule or event
   choices names that id now; size (2 MiB) and type (`sniff`) are checked again on the bytes.
   Not chosen, deleted, changed on disk and unknown are one answer, `404 no_sound`, so a device
   cannot ask what is in the library; a malformed id is `400`. At most 4 a second per device
   (`429`). No name, id or path in an answer, in Activity or the log. A device removed on the PC
   is refused at once, also when the file was being read. Any refusal, or no file within 3 s,
   plays the plan's `fallback_tone`.
2. **Per-device choices**, in that browser only: on or off (off by default), Mute, Critical
   only, Volume, Tones and own sounds, Spoken callouts, passed to `playbackSteps`. What each
   alert plays stays the PC's choice (the alert's `plan`). **This device** has them all with a
   **Test sound**; the alert banners have Turn on, then Mute.
3. **Tap to enable.** Off until the player turns it on. Kept on after a reload, but browsers
   start audio only after a tap, so the page says "Tap anywhere to start the sound" until then.
4. **The device without the PC** (`pc_sound`). `deliver()` resolves the plan whenever
   Notifications is not Off and says apart whether the PC plays it (`Alert::pc_sound`, "In app
   + sound"). The PC's windows go by it, a device ignores it. The mirrors the bridge serves
   (`sound`, `speech`) and the stream overlay's plan are set with "In app + sound" only, as
   before. A Game.log event's own sound follows the same rule.
5. **Never twice, never old.** The PC keeps no alert for a device that is away, so a reconnect
   brings none back. What was under way when a phone slept is dropped by age: each event with
   alerts carries `sent_ms` (the PC's clock) and `/api/me` gives `now_ms`, so the page knows how
   far the clocks differ; older than 10 s (a missile's 5 s) shows and plays nothing. The same
   alert is taken once per page, and played by one tab only (the last 32 are remembered in the
   browser).

Settled here (defaults taken, the owner may change them):

- **Not cached by the browser.** The first plan was "cacheable by id". The answer is `no-store`
  instead: the page keeps decoded sounds in memory, so none of the player's files stay on a
  device that is removed.
- **Notifications Off stays off everywhere**, devices too: there are no alerts to send then.
- **A content pack's sound is not served**; the device plays its tone or speaks, as before
  ([v2-content-packs.md](v2-content-packs.md)).
- **The PC's Mute, Critical only and volumes are the PC's**, the device's its own.
- **The sound choices are edited with "In app + sound" chosen** (as before); they are kept, and a
  device plays them, after switching to "In app".

Left: hear it on a real phone and tablet (Android Chrome, iOS Safari), incl. an own Ogg on iOS,
which may not decode there (its tone plays then).

## Changelog

Release-please builds `CHANGELOG.md` from the conventional commits (`feat(telemetry): ...`,
`feat(app): ...`); no hand edit.
