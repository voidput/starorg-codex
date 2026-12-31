---
title: "Stream overlay (OBS): Live telemetry as Browser Sources on this PC"
tags: [docs]
updated: 2026-12-30
---

# Stream overlay (OBS): Live telemetry as Browser Sources on this PC

The stream overlay serves small transparent pages of Live telemetry (ship status, alerts, the
tracked contract, session stats) for OBS Browser Sources on the same PC. It is in every shipped
build (the app's `overlay` cargo feature, in `default`) and off until you turn it on. A build
without the feature (`--no-default-features`) opens no socket and its card says "Not part of
this build."

Written from the code: `app/src-tauri/src/overlay.rs` (server and host), `overlay/views.rs`
(presets, cosmetics, URL), `overlay/project.rs` (what a page gets), `overlay/alert_text.rs`,
`overlay/obs.rs` (Add to OBS), the card `app/src/components/settings/OverlaySection.svelte` with
`OverlayObsSetup.svelte`, and the page `app/src/OverlayApp.svelte` with `lib/overlay/sound.ts`.
The design is in [the spec](plans/specs/obs-overlay.md).

## Where it is

The **Stream overlay (OBS)** card has its own page in the sidebar: Overlays & screens > Stream overlay. The
switch is off by default. With it on, the server listens on `127.0.0.1:8768` (or the port you
set) while Live telemetry is on. It stops when either goes off, and when the app quits. A port
in use is an error; the overlay never moves to another port, because the OBS URL must not change.

The port is refused when it is below 1024, the game's telemetry port, the telemetry bridge's
port or LAN view's port. Changing it changes every OBS URL.

## Add it in OBS

Under the selected overlay, **Add <overlay> to OBS** does it in one click or lists the steps.

### Add to OBS (obs-websocket v5)

The app connects to OBS's own WebSocket server (OBS 28 or newer: **Tools** > **WebSocket Server
Settings** > **Enable WebSocket server**) on `127.0.0.1:<port>`, port 4455 unless the user types
another (saved as `[overlay] obs_port` when not 4455). Any address other than loopback is
refused before a socket opens (`obs::add_source`); the host is not configurable.

The whole call, WebSocket handshake included, has one 15 s deadline (each read waits at most
5 s and never past it), so a listener that keeps sending pings, unknown messages or one header
line at a time cannot hold the button.

1. Hello (op 0) within 5 s; with `authentication`, Identify (op 1) carries
   `base64(sha256(base64(sha256(password + salt)) + challenge))`. No Hello in time: "did not
   answer as OBS 28 or newer does" (OBS 27 and older, or not OBS); text that is not JSON: "not
   as OBS's WebSocket server does".
2. `GetCurrentProgramScene`.
3. **This overlay's own source**: `GetInputList` (kind `browser_source`), then
   `GetInputSettings` for each until one matches: names starting with "StarOrg Codex" first,
   then the others (128 in all). The address of another source is compared and nothing else:
   never kept, logged or shown. The one
   whose `url` is this overlay's page (`http://127.0.0.1:<any port>/o/<id>` or `localhost`, any
   query) gets `SetInputSettings` (overlay mode) and keeps the name it has in OBS. So renaming
   the overlay in the app, or the source in OBS, neither orphans nor duplicates it, and a source
   made by hand under any name, or by the first build ("StarOrg Codex overlay"), is found the same way. Then
   `GetSceneItemId` in the current program scene; not there (600): `CreateSceneItem`, so the
   source shows in the scene OBS shows now, as a new one would. Sources inside a group are not
   looked into.
4. **Else** `CreateInput` in that scene: `inputName` "StarOrg Codex: <overlay name>" (control
   characters dropped, white space folded, the name cut to 64 characters, the id when empty),
   `inputKind` `browser_source`, `inputSettings` `{url, width, height, reroute_audio}`
   (`reroute_audio` is "Control audio via OBS": true while the overlay plays alert sounds),
   enabled. If that name is held by anything else (601: two overlays with the same name, another
   kind of source or a scene; 602: not an input), it tries "StarOrg Codex: <overlay name> (<id>)" once; held too,
   the card says to rename that source. A source that is not this overlay's is never changed:
   adding overlay B never touches overlay A's.

Plain errors, one sentence each: OBS not reachable (where to turn the WebSocket server on and
the port), password needed, wrong password (close 4009), too old (`rpcVersion` 0, close 4010
or request 204), no Hello, not OBS, name taken, no answer in time, OBS's own refusal comment
(capped at 160 characters). None carries the password. Scene and source names from OBS reach
the card message with control characters dropped and cut to 160 characters.

Afterwards only `[overlay] obs_port` is written, into the settings as they are then: a switch
changed while OBS answered is kept.

**The password.** Typed on the card, sent for the one call (`OverlayObsAddRequest.password`,
redacted in `Debug`), held in an `ObsPassword` that prints as `ObsPassword(..)`. **Remember
the password on this PC** (off) keeps it in the app's token store slot `obs-websocket` (OS
keyring, else an owner-only `starorg-tokens/obs-websocket.token`, read back exactly, spaces
kept), and only when OBS asked for a password and took this one. If OBS asked for none, nothing
is remembered, a kept one stays, and the card says "OBS asked for no password, so nothing was
remembered". Adding with the switch off deletes a kept one; **Forget password** too. Where it is
kept is recorded in `app.json` (`obs_password`, no value), as the telemetry passphrase does:
`overlay_obs_info` answers from that record and never reads the secret, so a locked keyring
never shows as "not saved". The card clears the typed password after every call and when
another overlay is picked. It is never in `config.toml`,
a log, an error or Activity.

Commands: `overlay_obs_info`, `overlay_obs_add`, `overlay_obs_forget` (app crate only; the CLI
gains nothing). Tests run against a fake obs-websocket server on loopback
(`overlay/obs_tests.rs`).

### By hand

The card's numbered steps:

1. In OBS: **+**, then **Browser**.
2. Leave **Local file** unticked. Paste the overlay's URL (**Copy address**) into **URL**:
   `http://127.0.0.1:8768/o/<id>`. The app always writes `127.0.0.1`, never `localhost`: the
   server is IPv4 only.
3. Enter the **Width** and **Height** the card shows (**Copy size**).
4. Tick **Control audio via OBS** when the overlay plays alert sounds; otherwise leave it off.
5. Leave **Custom CSS** as OBS sets it. The page's background is transparent.
6. Recommended: **Shutdown source when not visible**, **Refresh browser when scene becomes
   active**, a custom frame rate of 30.
7. **Page permissions** set to **No access to OBS Studio**.

The card ends with where OBS's WebSocket setting is (Tools > WebSocket Server Settings).

The page reconnects on its own after the app restarts and reloads once when the app's build
changes.

## The overlays

| Id | Name | Draws | Size | Corner |
|---|---|---|---|---|
| `ship-bar` | Ship status bar | bar | 1280 x 64 | bottom |
| `ship-card` | Ship card | bar | 320 x 200 | bottom left |
| `shields` | Shields | shield diagram | 220 x 220 | bottom left |
| `hull-fuel` | Hull and fuel | hull, H2, QT fuel | 360 x 140 | bottom left |
| `speed` | Speed | speed, G, quantum ring | 280 x 210 | bottom right |
| `alerts` | Alert pop-ups | alerts | 480 x 240 | top right |
| `mission` | Mission tracker | tracked contract | 440 x 160 | top left |
| `session` | Session stats | session | 360 x 180 | bottom right |
| `full` | Everything | bar, alerts, mission, session | 1920 x 1080 | centre |

**Duplicate as custom** copies a preset into `custom-1` to `custom-4`. **Reset** puts a preset
back to its defaults; on a custom copy it is **Remove**.

## Look (per overlay)

The card's **Look** section edits each overlay's cosmetics. Each change is saved at once in
`config.toml` (`[overlay.views.<id>]`, only what differs from the preset):

| Setting | Values |
|---|---|
| Style | Graphic (gauges, segmented bars, shield diagram) or Text |
| Frame colours | Overlay colours or Ship maker (overlays that draw the ship) |
| Motion | On or off (also off when the system asks for less motion) |
| Width, Height | 120 to 3840, 40 to 2160 CSS px: the layout box; enter the same in OBS |
| Corner | top left, top, top right, left, centre, right, bottom left, bottom, bottom right |
| Theme | HUD, Dark, Light |
| Plate opacity | 0 to 100 % (0: no plate, outlined text) |
| Scale | 50 to 300 % |
| When data stops | Hide or dim |
| On foot | Hide the bar, or show health and oxygen (overlays with the whole ship bar) |
| No contract | Hide the tracker, or say "No tracked contract" (overlays with the mission tracker) |

A typed number outside its range is brought inside it before saving, and the card says so. The
app refuses a value out of range or an unknown key with "That overlay setting is not one the
app knows, or a value is out of range."; the card shows that under the fields. When the
asked scale does not fit the box, the page lowers its own scale until it fits, never below half.

## The URL with options

**Copy URL with options** writes every cosmetic key the overlay uses:
`http://127.0.0.1:8768/o/<id>?v=1&w=..&h=..&corner=..&theme=..&bg=..&scale=..&stale=..&style=..&anim=..`,
plus `accent` on overlays that draw the ship, `foot` with the ship bar and `empty` with the
mission tracker. A value in the URL overrides the saved one for that source; keys left out
follow the app. Unknown keys are ignored, a bad value keeps the saved one, and a URL over 512
characters or with a version other than `v=1` sets nothing. `accent=maker` draws maker colours
only where the saved accent is Ship maker (the app serves the maker only then).

The URL never carries a privacy switch, a widget list, sound, a host or a token.

## What each switch serves

Privacy switches are per overlay, kept only in the app (never read from a URL) and applied in
Rust before anything is sent: the page never receives a value it may not show.

| Switch | Default | What it adds |
|---|---|---|
| Earnings | on | Earned and net this session (never the balance) |
| Mission rewards | on | The tracked contract's blueprint reward count. The aUEC reward has no source yet and is not shown |
| Location | off | Where you are, the quantum destination, and the mission title and objective in full |
| Ship name | off | The name you gave the ship (the class shows either way) |
| CrimeStat | off | The CrimeStat level and its alerts |
| Other players' names | off | Titles and objectives of contracts other players made |
| Shard | off | Shard name and count |

- **Location off and missions.** The app has no list of place names wired to the overlay yet,
  so it cannot hide just the places in mission text. With Location off the mission tracker
  shows "Contract", the progress and the time left, with no title and no objective.
- **Player contracts.** A contract the game data does not know, or one you joined, shows as
  "Player contract" with no objective unless Other players' names is on.
- **Your handle.** The saved switch (`own_handle`) exists, but nothing gives the overlay a
  handle, so the card does not offer it and "Shows" never lists it. A saved value is kept.
- Alerts follow the overlay's own filter (lowest severity, four categories) and the app's
  Notifications setting: with Notifications off only **Test alert** shows. Alert text comes from
  a fixed table in the app, never from the game's own words. Leaving armistice needs Location on.

The card lists, per overlay, what it puts on stream ("Shows: ...") and warns while a sensitive
switch is on.

## Alert sounds

**Play alert sounds in the overlay** (`[overlay.views.<id>] sound.play`, off on every preset,
offered only with the alerts widget) makes the page play the alert's tone or recorded voice
line, through the same playback code as the app (`soundPlan.ts` `playbackSteps`,
`alertSound.ts`, `telemetryAlerts.ts` `AlertPlayer`).

- The sound rides on an alert card the overlay already shows (`overlay_alert` first), so the
  overlay's severity filter, categories and privacy switches decide what is heard as well as
  seen. Only with Notifications on In app + sound does an alert carry a sound plan for the stream.
- `project::overlay_sound` serves `{tone, voice: {pack, rule} | null, fallback_tone, spoken}`:
  ids of the app's own tones and a voice line only when the bundle has it. Never the spoken
  words, an own file's name or the volume. An own file plays its fallback tone.
- The page turns speech synthesis off (`allowSpeech(false)`): a spoken alert plays its voice
  line, else the stand-in tone (the rule `speak` already uses when no voice is there). OBS's
  browser usually has no voice, and the words could name a place.
- Played at full volume with the default playback prefs: OBS's Audio Mixer sets the level. The
  app's Volume, Mute and Critical only do not apply to the overlay, so muting the app ("Mute
  sounds") keeps the overlay audible: the card says so, for anyone whose OBS also captures the
  desktop (both would be heard).
- The page imports `lib/voiceAssets.ts`: the voice lines join the overlay's manifest closure and
  are served by exact route (`audio/ogg`). The server reads each one only on its first request
  (`served_assets::Page::lazy`), so about 10 MB is not loaded while no overlay plays a line.
  The 120 KB gzip budget counts JS and CSS only.
- Two overlays with sounds on, both in the stream, both play every alert; the card says to turn
  it on for one only.
- The plan is the stream's: the PC's choices with those set apart for the stream in place
  (`SoundSettings::for_stream`, [alert-sounds.md](plans/specs/alert-sounds.md#stream-sounds)).
- **Test alert** with sounds on plays the stream's Hull critical sound (critical tone when the
  choices cannot be read); **Test** under **Stream** in the alert settings plays any alert.
- OBS mixes the page's audio only with "Control audio via OBS" ticked (`reroute_audio`); Add to
  OBS ticks it when sounds are on. The URL never carries the sound switch.

## Never served

The wallet balance (not even read), your handle, the contract giver, blueprint names, the
server address, ports and session ids, entity ids, file paths, settings, Activity, recordings
and the passphrase. There is no route that changes anything and none that presses a game action.

## Security

- Binds `127.0.0.1` only and drops peers that are not loopback: other computers cannot reach
  it, and there is no firewall prompt.
- GET only. Host must be `127.0.0.1:<port>` or `localhost:<port>`; a foreign Origin or a
  cross-site `Sec-Fetch-Site` is refused. No CORS header.
- Every answer carries a strict Content-Security-Policy, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer` and `Cross-Origin-Resource-Policy: same-origin`. Refusals are
  an empty HTML page, so no error text can show on stream.
- **No token.** Only programs on this PC can connect, and a token would be a secret shown in
  every OBS screenshot. The URL is safe to show on stream. A program running on this PC as you
  can read what the overlay serves, as it can read the bridge and `Game.log`.

## Limits

- 16 connections and 8 event streams in all; 4 streams per overlay id. Over the cap a page gets
  an empty 503 and retries. The card shows "N of 8 overlay pages open": the event streams, one per open OBS source.
- The ship values are sent at most 4 times a second, the slower parts every 2 s, a heartbeat
  every 15 s.
- Live telemetry's stream runs for the overlay only while an OBS page is open, and stops 10 s
  after the last one closes.
- **Sample data** shows made-up values on every overlay and panel source (never mixed with real ones) and turns
  itself off after 5 minutes.

## Links from another program

A program on this PC can press the card's two test buttons by opening one of three links (the
[OBS plugin](https://github.com/voidput/starorg-codex-obs) does, from its own dialog):

| Link | Does |
| --- | --- |
| `starorg-codex://overlay/sample` | Sample data on (off again by itself after 5 minutes) |
| `starorg-codex://overlay/sample-off` | Sample data off |
| `starorg-codex://overlay/test-alert` | One Test alert on every overlay that shows alerts |

- A link acts only while the overlay is on and listening. It never turns on the overlay, Live
  telemetry or anything else, changes no setting, and does not bring the window forward.
- There are no other links and no options: a query, a fragment or any other path is ignored.
- `sample` while Sample data is on changes nothing: the 5 minutes are not started again.
- `test-alert` needs an OBS page that is connected, as the button does.
- Each link writes one Activity line. An ignored link is noted with its length and the reason,
  never the link.
- Opened while the app is not running, a link starts the app and is then ignored, unless the
  overlay is already listening by the time the link is read.
- The overlay server itself stays read only: these links do not go through it.

Any program, and a web page once you confirm the browser's question, can open such a link. The
most it can do is show made-up values on your overlays for 5 minutes, or one sample alert card.

Source: `app/src-tauri/src/deeplink.rs` (`parse_overlay_link`, `receive_overlay`).

## Not verified

- **Add to OBS has not been run against a real OBS.** It is tested against a fake
  obs-websocket v5 server only (auth, create, update, wrong password, too old, not running,
  loopback only). Real OBS's answers (field names of `GetCurrentProgramScene`, `CreateInput`
  on a scene in Studio Mode, the 601 code) follow the protocol document.
- **Alert sounds in OBS's browser are unheard so far:** autoplay without a click in OBS's CEF,
  `reroute_audio` mixing, and the Audio Mixer entry.

- The three links on Windows (a `start`, the plugin's buttons in OBS on Windows). On Linux
  they were opened through the system on 2026-12-23 (`xdg-open`, and the OBS plugin's three
  buttons in OBS 33) against a debug build with the overlay on: sample data on, a repeat (no
  change), a test alert, sample data off, and a link with a query (ignored). With the app
  closed, the link starts the app and is then ignored (the overlay is not listening yet).
- No run in a real OBS yet: CEF's behaviour (transparency with OBS's default custom CSS, what
  a failed first load draws, reconnects after an app restart, the connection limit, CPU at
  4 Hz) is untested. The renders use Chromium with a stand-in stream.
- No end-to-end run with a real game: real shield faces (of four, the left one was seen in game and
  the others follow the publisher's own list; other counts are not known),
  real alerts and the real missions view are covered by unit and loopback tests only.
- CPU and memory over hours, on Windows and Linux.

## Panel overlay sources (your own panels)

Designer > Panels > **Use as overlay** makes one of your panels an overlay source: a name, a look,
a width and height (give the OBS source the same), and a CrimeStat switch (off by default). Up to
eight, each at `http://127.0.0.1:<port>/p/panel-<n>` on the same server, guard and switch as the
overlays above; nothing is served while the overlay is off. A built-in panel or one from a
content pack is copied into your panels first. Then **Add to OBS** makes the Browser Source, as
for the overlays above (or by hand, under it). Sources are listed (with Add to OBS, Copy URL and
Remove) under Designer > Panels.

What a panel source serves (`app/src-tauri/src/overlay/panels.rs`,
`app/src-tauri/src/designer/panel_overlay.rs`):

- the panel rebuilt by allowlist in Rust: its elements and their named fields only, text cleaned
  and capped, rules checked by the Rust twin of the designer's rules, unknown element kinds as
  empty placeholders; **buttons become state lamps**: no action name is ever served and no route
  presses anything;
- a value stream with **only the signals that panel reads** (its bindings and the signals its
  rules read), never an identity-class one (handle, wallet, ship name, seat, shard, location),
  CrimeStat only with the source's switch on, plus the link state. With the switch off the count
  and severity of active alerts leave the CrimeStat alerts out, and `alert.fired` (a counter of
  every alert) is not served. Changing the switch reaches an open page within about 2 seconds;
- the look: a built-in by name, or yours rebuilt by allowlist (the page checks every token again).

Only with the source's **Show teammates on stream** switch on (off by default; offered for a panel
with a team part), the stream also has a `team` event with your relay's teammates, for the team parts:
names, ships, values and states, never a place. With it off the parts are left out and the
relay is not asked. In a version without the relay (2.3) the switch is not offered and the parts are left out. With **Sample data** on, the page draws a made-up team instead.

The page (`panel-overlay.html`, its own entry) draws with the same panel drawing as the app
(`PanelBody.svelte`) on a see-through background. History lines read N/A there (the history is not
sent). While nothing streams the page holds no value (NO DATA, STALE), and when the connection
breaks and one reconnect fails (the overlay was switched off, the source removed, the app quit) it
draws nothing, as the overlays above do. With **Sample data** on, a panel source gets made-up
values for its own signals (from the signal list, never from the game), its CrimeStat switch
applied. One panel is read up to 20,000 entries; the rest of a longer one is left out. Its pages
count in "N of 8 overlay pages open". Several panels in one source, page logic and parts that show
only at times: an overlay design, next.

## Overlay designs (a whole overlay as one source)

The same designs can also show over the game itself, in a window of the app instead of OBS:
[Game overlay](user-guide.md#game-overlay-experimental).

**Overlays & screens > Designer > Overlays** makes a whole stream overlay on a canvas the size of the stream
([user guide](user-guide.md#your-own-stream-overlay)). Up to eight, kept with your panels and looks,
each at a fixed address: `http://127.0.0.1:<port>/d/overlay-<n>`, on the same server, guard and switch
as the overlays above. **Add to OBS** makes one Browser Source with the canvas's size; pressed again it
updates that source.

What it serves (`app/src-tauri/src/overlay/designs.rs`, `app/src-tauri/src/designer/overlay_design.rs`):

- `GET /d/<slot>` (the page), `/events` (its stream) and `/probe`. A place with no saved design answers
  404. There is no route that presses or changes anything;
- the design rebuilt by allowlist in Rust, its panels and looks as for a panel source: buttons are
  lamps, unknown parts are empty places. Rules and page logic are never sent: Rust works out which page
  and which parts show, and sends only that;
- only the values that the parts showing now read. Never one that says who you are; CrimeStat only with
  the design's own switch on. Values go out at most four times a second, a sign of life every second;
- alerts in words only while the page has its **Alerts in words** part showing, with a sound only when the design's
  switch is on. They pass the filter of a new preset overlay: Warning and up, no location. A part whose
  rule cannot be read is left out, never shown;
- while the game is not sending or the connection breaks, no value stays on the page; after one failed
  reconnect it draws nothing.

The page is `design-overlay.html` (its own entry); parts come and go in 0.2 s, or at once where the PC
asks for less motion. A change you save reaches an open page within about 2 seconds. Its pages count in "N of 8
overlay pages open"; **Sample data** and **Test alert** work on it too.
