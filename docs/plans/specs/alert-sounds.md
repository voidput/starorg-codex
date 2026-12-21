---
title: "Alert sounds: per-alert choice, volumes, own files and Game.log event sounds"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Alert sounds: per-alert choice, volumes, own files and Game.log event sounds

Tracking issue: [#114](https://github.com/voidput/starorg-codex/issues/114). Branch `feat/alert-sounds`, cut from
`origin/dev` `1ff5269`. Owner request: "make both remote lan and app have configurable sound
notifications". This stage is the **app (PC) side and a reusable engine**; the paired LAN
device (remote) is a later stage, described at the end so that stage adds as little as
possible.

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
   speakers) so nothing clips; one alert plays at a time and a critical one cuts in.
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
`SoundPlan { tone, speech, file, fallback_tone }`. The app's alert hub puts that plan on each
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

Ten, all generated in code (no audio file): `info`, `warn`, `critical` (the three that were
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
| `[experimental.telemetry_rule_sounds]` | rule id = choice | none |
| `[experimental.telemetry_event_sounds]` | event kind = choice (silent is no entry) | none |

Unknown rule ids, event kinds, tones, file ids not in the library, and volumes above 100 are
refused whole on save. A rule removed from the rules file keeps its key harmlessly.

## Own sound library

`starorg-core/src/telemetry/sound_library.rs`; folder `<data>/telemetry/sounds/` (storage area
"Live telemetry alert sounds", not part of the cache, listed in Storage).

- **Caps:** 2 MiB per file, 10 s, 32 files, names up to 60 characters.
- **Checks:** the format is sniffed from the bytes (RIFF/WAVE, OggS with Vorbis or Opus,
  MP3 frames after an optional ID3v2 tag), never from the extension; the length is read from
  the header (WAV data size, Ogg's last granule, MP3 frame count). Anything else is refused
  with a plain reason.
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

Offered for every Game.log event kind that **no alert rule watches** (`EVENT_SOUND_KINDS`; a
test fails when a new kind is added without a decision): game started (`log_started`), back at
the main menu (`session_leave`), entered a system (`session_system`), disconnected
(`session_disconnect`), a ship nearby (`nearby_ship`), quantum route set (`qt_route`), vehicle
released (`vehicle_released`), vehicle destroyed (`vehicle_destroyed`), spawned (`spawned`),
respawned (`respawned`). Kinds a rule watches (refinery done, quantum arrival, joins, deaths,
...) sound through that rule only, so nothing plays twice. Mission accepted/completed/failed
are not events today (the Missions view is state); they are not offered.

Guards: only with In app + sound and a chosen sound; an event older than 30 s plays nothing
(the stream's start and a Game.log read from its start replay old lines); one kind at most once
a second. They travel as `sound_only` alerts (`event:<kind>`) through the existing alert path,
so no sink changes: they are never toasted, listed in the Alerts panel or served by the bridge
(the relay does not carry alerts).

## Who plays (single owner)

`soundOwner(displaySetting, displayOpen)`: the **display window** when "Play sounds in the
display window" is on and the display window is open; otherwise the **main window**. Never
both. The main window follows the display's open state (the existing display events); the
display reads the setting every 5 s and on focus. Toasts stay in the main window always. This
adds no background work: alerts are still checked only while a stream runs.

## UI

Native inputs only (select, range, switch, buttons): keyboard and screen readers work; 44 px
targets on touch screens (`pointer: coarse`) and in the display bar; light and dark checked
with the render scripts (`render-screens.cjs settings-telemetry-sounds`,
`render-display.cjs sound` and `main`).

## Remote stage (later; not in this change)

What a paired LAN device needs on top of this, and nothing else:

1. An **authenticated, size-capped route** that returns a library file by id (the same id
   check as `telemetry_sound_data`, the pairing's auth, at most the 2 MiB cap), feeding the
   device's `setFileLoader`.
2. **Per-device prefs** kept on the device (volume, tone and speech volume, mute,
   critical-only, on/off), passed to `playbackSteps`; the PC's per-alert choices arrive as the
   alert's `plan`.
3. **Tap to enable**: sound stays off on the device until it is tapped (browsers need a
   gesture; the device also defaults to off).

**Privacy note for that stage:** the sound files a user adds would then go to their own paired
devices on their LAN (only on request, by id, authenticated); spoken text is the alert text
already shown there. Nothing goes to the internet. This stage sends nothing anywhere.

## Changelog

Release-please builds `CHANGELOG.md` from the conventional commits (`feat(telemetry): ...`,
`feat(app): ...`); no hand edit.
