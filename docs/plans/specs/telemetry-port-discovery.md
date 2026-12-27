---
title: "Live telemetry: find the game's port and passphrase (Windows: never sees the game)"
tags: [docs, plans, specs]
status: active
updated: 2026-12-20
---

# Live telemetry: find the game's port and passphrase

On the owner's Windows PC (Microsoft Store build) the Live telemetry page never saw the game,
while it works on the owner's Linux PC. This spec records the evidence, the rules the app now
follows to find the game's telemetry service and its passphrase, what is still unverified, and
how to check it on a Windows PC. Parent spec: [live-telemetry](live-telemetry.md); privacy:
[Live telemetry](../../privacy.md#live-telemetry-experimental-off-by-default).

## Evidence

- The page's "game running" state was only the gRPC link to `127.0.0.1:<telemetry_port>`,
  default 50051, and the setup help told the user to set two launcher environment variables
  (`GRPC_CLIENT_SERVER_ENABLED`, `GRPC_CLIENT_SERVER_PORT`). The owner's Linux launch script
  sets them, so the game bound 50051 there.
- The game's own setup notes for 5.0 need only the `USER.cfg` lines
  (`server.game.telemetry.enabled = 1`, optional `server.game.telemetry.trigger.actions.enabled = 1`);
  no environment variables. The game's **default port is 2942** on 127.0.0.1; when it is taken
  the game may move up (the game's own tooling looks at 2942 to 2945). 50051 was only ever what
  this app's own help told people to set.
- The game writes the address it serves on into `Game.log` at start (shape; values fake):

  ```text
  <ts> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]
  <ts>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:2942 [Insecure]
  ```

  and, near the top, echoes what it received: `[Env Var  ] GRPC_CLIENT_SERVER_PORT=<n>`,
  `[User CFG ] server.game.telemetry.enabled=true`. Before this change the app read none of
  it (`gamelog/missions/tests.rs` asserts the address line is not a mission line).
- **Screenshot from the owner's Windows PC** (after the notes above, overriding the "wrong
  port" guess for that PC): "Cannot reach the game: the game refused the telemetry passphrase
  ...", chips Unreachable, steps "USER.cfg line: set", "Game running: not yet", while the app's
  header said the game runs. So the app *did* reach the service on the right port and the game
  answered `UNAUTHENTICATED`. The step "Game running: not yet" was wrong too: a refusal proves
  the game runs.
- The passphrase was read **once** at stream start (game profile first, then USER.cfg) and
  reused on every retry, so a profile written later, a changed passphrase, or a USER.cfg value
  that differs from an older profile value failed until Stop/Start. On the owner's Linux PC
  both hold the same value, so Linux cannot tell which one the game prefers.
- The game's own tool reads the passphrase from the game profile by default and lets the player
  type one.

## Rules chosen

### Passphrase (goal 0, first)

- **Candidates**, read again on **every** connection attempt (two small files; the attempts
  are bounded by the existing backoff, 1 s doubling to 10 s, so never a tight loop and at most
  one read per retry): a typed one first, then one remembered on this PC (opt-in, below), then every reading of
  `server.game.telemetry.passphrase` in `USER.cfg`, then `GameTelemetryPassphrase` in
  `user/client/0/Profiles/default/attributes.xml`. Distinct, non-empty values only. The source
  that worked last (memory, per channel) goes first next time.
- **USER.cfg before the profile** when both exist and differ: the game's setup notes describe a
  fixed passphrase in USER.cfg and, without one, a generated one saved in the profile, which
  suggests USER.cfg wins. **UNVERIFIED**, and there is counter-evidence (UNVERIFIED item 1).
  The order decides only which one is sent first: both are tried in every attempt, paced so the
  game's limit on wrong passphrases cannot refuse the right second one (next point).
- **Trying them**: one cheap unary call (`ListTriggerableActions`) per candidate with the
  `authorization` header; the first the game takes is used for the stream. The game refuses
  every passphrase for about a second after a wrong one ("Too many wrong telemetry passphrases.
  Retry after one second.", per the reference API notes; its gRPC code is unknown), so after
  any refusal in an attempt, the passphrase-less probe included, the next call waits 1.1 s; a
  rate-limit answer is recognised by its message, waited out and asked once more, and never
  counted as a refused source. All refused: link state
  `passphrase_refused { tried: [source names] }` (the game is running); the next attempt reads
  the sources again. While refused, the retries do not report "connecting" in between, so the
  page and its passphrase field stay put.
- **No passphrase yet**: the game's "Game telemetry has no passphrase yet. Retry later." (first
  start; gRPC code unknown) is recognised by its message, whatever the code, and becomes its own
  state `no_passphrase_yet`: the game counts as running, the page says to open Options > Comms
  in the game or wait. Never "Game not running".
- **A choice the game could not check** (a schema without `ListTriggerableActions`): the stream
  decides; when it refuses, that source goes last in the next attempt, so the next candidate
  gets its turn.
- **Which source worked** is shown by name on the page ("Passphrase that worked: game
  profile.") so a Windows check can answer UNVERIFIED item 1.
- **Parsing USER.cfg** like the game would: a UTF-8 BOM on line 1, CRLF and surrounding
  whitespace are ignored; a commented-out line or a longer key is no match; the **last** line
  counts (a cfg runs top to bottom). Whether the game strips quotes or a trailing `; comment` is
  **UNVERIFIED**, so each reading is a candidate: unquoted first, the quoted form second, the
  comment-cut one last. **The profile**: any attribute order, single or double quotes, named
  and numeric XML entities.
- **Check** like the game's own tool: printable ASCII only, 1 to 128 characters (the game's
  limit per the reference API notes). A file value that fails is reported by source name ("USER.cfg: the passphrase may hold
  printable ASCII characters only"), not dropped silently as before.
- **Typed passphrase** (Live telemetry page, password field shown on a refusal): sent to the
  app once (`telemetry_passphrase`), the field empties; the app holds it in **memory for this
  app session only**, for that channel only, and forgets it whenever the stream ends (the
  page's **Stop**, a host stop from elsewhere such as the bridge, a replay start) and on a
  **channel change**. Never in settings files, logs, events, status text (only `typed: true`), crash
  output, the relay, recordings or the contract samples; `Debug` of every type that carries it
  shows no value.
- **Remember passphrase on this PC** (owner decision 2026-12-20; opt-in, off by default): a
  switch under the passphrase field and in Settings (More from Live telemetry). On, a
  passphrase **typed** on the page is also kept per channel (`<install>/<channel>`) in the
  existing token store (`tokens::Slot::TelemetryPassphrase`: the OS keyring, else an
  owner-only file `starorg-tokens/telemetry-passphrase.token` in the config folder); the UI says
  which (`passphrase_memory.store`). Saved only once the game took that typed value (the
  connection that used it, `DialState::typed_taken`; the backend saves it at its next status or
  Activity read): a typo is never kept. Files' passphrases are never copied there. Loaded into
  memory once at stream start; tried right after a typed one (`PassSource::Remembered`, shown as
  "remembered on this PC"). **Forget** on the page drops that channel's typed and remembered one;
  Forget in Settings drops all; switching it off drops all. If the keyring refuses the delete,
  the app says plainly where it is still kept (the UEX token card's wording); unlike the UEX
  token it is a dial source, so with the switch still on it would be read again at the next
  stream start: the message says so and `saved` follows what the store still holds, so Forget
  stays offered for a retry. A keyring that will not take a rewritten entry (refused, or
  accepted and lost) while it still serves the older one is an error with nothing changed
  (`KeyringOrFile::set`): a file copy would sit behind the keyring entry, which is read first. The switch and where it was kept are in `app.json`
  (`telemetry_remember_passphrase`, `telemetry_passphrase`: a store kind, never a value). Never
  logged, never in events, Activity, samples or diagnostics; `Debug` redacted.
- **Never shown**: no value, length, hash or fragment anywhere; refusals list the sources by
  name ("typed", "USER.cfg", "game profile") and say where the player finds the passphrase
  (Options > Comms) and that restarting the game writes it to the profile.

### Port (goals 1 and D)

- `DEFAULT_PORT` is **2942**. Dial order (`starorg_core::telemetry::discover::dial_order`):
  1. the address line of the **current** channel's `Game.log` (read from its head, at most
     1 MiB; `logbackups/` never): **that address only** (the game is the truth about where it
     listens, and a new game start writes a new log). The line counts only when it is the
     first `[sc.game.telemetry.v1.GameTelemetryService]:` line right after the `<timestamp>`
     and after the `<GRPC Server> Services configured` header; parsing stops there. A line left
     behind by a closed game does **not** just find nothing: LIVE and PTU share the default
     port, so another channel's game (or another program) may hold it now. So the log address
     is proven only while this channel's game process is seen running (`running.rs`, Linux and
     Windows); otherwise it is probed without a passphrase first like any other port;
  2. otherwise: the launcher port variable the running game received (log echo, else the game
     process's environment on Linux), the port that worked last for this channel (memory),
     `telemetry_port` from Settings when it is not 2942 to 2945 or 50051, 2942, 2943, 2944,
     2945, the launcher variable of a next launch (launch scripts, Windows user environment,
     this app's environment), and **50051** last (setups made from our old help text).
- **Passphrase only to a proven service**: a port the game named in its log while its process
  runs qualifies; any other port must first answer `ListTriggerableActions` **without** a
  passphrase, either with an answer or `UNAUTHENTICATED` (so it speaks gRPC for that service);
  anything else (`UNIMPLEMENTED`, not gRPC) is skipped. A refusal at a probed port does not end
  the attempt: the next candidates (the game moves up from 2942 when it is taken) are tried
  first, and the refusal is reported only when none takes a passphrase. Loopback only, always:
  a log address that is not loopback (`0.0.0.0`, a LAN address) or has a port outside 1024 to
  65535 is refused, reported, and the other candidates are used.
- **Accepted risk** (local redirect): a program on this PC that can write the channel's
  `Game.log` before the game's own address line, *and* listen on a loopback port while the
  game runs, could get the passphrase sent to it. Narrowed by the anchored, first-line-only
  match above; accepted because such a program can read `USER.cfg` and the game profile
  directly anyway. Nothing leaves the PC (loopback only, enforced in code and tests).
- **Settings migration**: `set_settings` has always written `telemetry_port` on every save,
  so a stored 50051 cannot be told apart from a chosen one. Stored values are left alone; a
  stored 2942 to 2945 or 50051 counts as that slot in the list (50051 last), any other value as
  "from Settings" after the game's own word. **Rule: the game's log address wins over Settings
  when it exists**, and the page says which address it dials and why.
- **Port notice** (owner decision 2026-12-20): when the log names a port and Settings holds a
  port of the user's own (`port_is_choice`: 1024 to 65535, not 2942 to 2945, not 50051) that
  differs, the Live telemetry page says "Game is listening on port <L> (from its log).
  Settings says <S>." with **Use <L>** (saves L as `telemetry_port`, redials at once) and
  **Keep <S>** (saves `telemetry_port_pinned = true` and `telemetry_port_dismissed = L` in
  `[experimental]`; both keys exist only after Keep, defaults store no key). Kept, the dial
  order is Settings' port alone ("from Settings", probed like any non-log port), while the log
  names L; a log naming another port asks again (and the log wins again until answered).
  Typing a new port in Settings drops the pin. Until the user chooses, the log's port is dialled.
  The mismatch is logged once per (L, S) pair in Activity, ports only. Notice and Activity line
  only while the game's process is seen: a log left behind by a closed game names a port nobody
  listens on, and Use must not save it (the log line is still dialled, unproven, as before). A
  stored 2942 (the game's default, written by earlier versions), 2943 to 2945 (the game's own
  ports, which keep their slot in the dial order) or 50051 (the legacy default) is not a
  choice: no notice. A choice redials at once (`Dialer::redial`, a
  `Notify`: the running stream ends and the next attempt dials the new choice; no busy loop).
- Redial: every attempt re-reads the log head, so a game restarted on another port is followed
  from the next attempt; no new timer, no busy loop. The reads (log head, launch scripts, the
  Windows registry, the process scan) run off the async workers (`spawn_blocking`), and the
  other candidates' connections are dropped as soon as one is chosen.

### Game.log switch (goal 2)

- The promises read first: "Read Game.log events" (`telemetry_gamelog`, off by default) reads
  the log for the Events panel, and privacy.md said "the server address, port and session ids
  in the log are never read into the app at all" (meaning the *game server's* address).
  "Import blueprints from Game.log" off: the app does not read the logs *for blueprints*.
- **Chosen**: reading the startup block for the port is allowed whenever **Live telemetry
  itself is on**, independent of "Read Game.log events": it is the game telling local tools
  where its local service is. Parsed and kept (memory, never stored): the telemetry service's
  loopback address, the three `GRPC_CLIENT_SERVER_*` echoes, the telemetry `USER.cfg` echo.
  No other line, nothing about the player, no game server address. privacy.md and the user
  guide say so. Owner question below.

### Launcher port variable (goal E)

- Sources, most trustworthy first: (1) the running game's own `[Env Var  ]` echo in the current
  `Game.log`; (2) Linux: the running game process's environment (`/proc/<pid>/environ` of the
  game process `running.rs` finds; our own user's process; Windows never reads another
  process); (3) a next launch: `export GRPC_CLIENT_SERVER_PORT=` in the launch scripts of
  the channel's Wine prefix (`sc-launch.sh`, `sc-prelaunch.sh`), the Windows user environment
  (`HKCU\Environment`, read only), this app's own environment (said as such: it is not
  necessarily the launcher's). Never written. A value that is not a port of 1024 to 65535 is
  reported as ignored.
- Use: (1) or (2) right after the log address and before 2942; (3) only after 2945.
- Show (page waiting state and Settings near the port): "Launcher port variable: not set (game
  default 2942)." / "set to <n> (seen in the game's log)." / "set to <n> (in sc-launch.sh,
  takes effect at next game start)." plus "This page is dialling <m>, not <n>" when they
  differ. `GRPC_CLIENT_SERVER_EXTERNAL` on anywhere: a warning (the service is then open to the
  network, guarded only by the passphrase).
- The CLI has no telemetry doctor or status output today, so nothing was added there.

### Setup text (goal 3) and diagnostics (goal 4)

- The `USER.cfg` line is the requirement; the variables are an optional "Fix the port" note
  (2942 as the example, still with "never set `GRPC_CLIENT_SERVER_EXTERNAL`").
- The "Fix the port" note says to pin a port only when other programs hold 2942 to 2945 all,
  and then to put a free port (for example 2950) in place of the 2942 shown.
- Waiting state: the address dialled and where it came from ("from the game's log", "the
  game's default", "from Settings", "the port that worked last", "from the launcher port
  variable", "from your launch setup", "this app's earlier default"); and from the current
  `Game.log`, only while this channel's game process has been seen for 60 s or more (while
  it loads, the USER.cfg echo is already there but the address line is not): the `USER.cfg`
  echo present but no service address -> "has not started its telemetry service (yet); if this
  stays after the main menu, another program may hold 2942 to 2945 (set the port variable), or
  try `GRPC_CLIENT_SERVER_ENABLED=1`; restart the game"; echo missing too -> "the running game
  has not read the line; check it in Settings, restart the game". The notes are cleared once a
  connection works, and the page reads them again every 15 s while nothing answers.
- The "Game running" step shows running on a refusal and on "no passphrase yet", and also when
  the app sees the game's process (the header's "Game running") while nothing answers on the
  telemetry port: the hero then says "The game runs but its telemetry service does not answer".
- Once connected, the page names the passphrase source that worked.

### Windows robustness (goal 6)

- Done: a `USER.cfg` with a UTF-8 BOM on line 1 is still recognised (no duplicate appended); a
  UTF-16 file says "saved as UTF-16; the game cannot read it either"; a read-only `USER.cfg` on
  Windows is refused with a message naming the Read-only attribute (never cleared for the user;
  Windows-gated test). The "game is closed" rule: Game.log growth since the last poll counts as
  a write now, and the time never goes backwards for the same file, so a last-write time that
  stays stale while the game holds the log open does not make a running game look closed
  (test with a held-open writer). Only growth past the size seen at the previous poll counts:
  catching up on an old log over several polls (4 MiB each) keeps the file's own time, so a
  log from a game closed an hour ago still says so (test). Linux behaves as before (its mtime
  moves with every write).
- Not done (listed for later): a Windows end-to-end run of the passphrase and port paths; a
  check of how the Store build's sandbox sees `HKCU\Environment` (the read is plain registry
  API, read only); a UTF-16 `USER.cfg` **without** a BOM (only the BOM is detected; Notepad
  always writes one); the log line `Endpoint '127.0.0.1:2942' Secured: False` noted in the
  reference API notes is not parsed (only the `GameTelemetryService]:` shape; a build writing
  only the other form falls back to probing 2942 to 2945); the 3 s connect timeout: on Windows
  a refused loopback connect is retried by the OS for about 1 to 2 s, so a slower PC could show
  "Unreachable: ... timed out" instead of "Game not running" at a log-proven address (not
  measured); and whether the game's process is seen for the Store build (`running.rs` matches
  the image path inside the channel folder; if it is not seen, the log address is probed first
  and the "service did not start" notes do not show).

## UNVERIFIED

1. Which passphrase the game honours when USER.cfg and the profile differ (we try both, paced).
   Counter-evidence to "USER.cfg wins": the reference API notes record a 5.0.205 `Game.log`
   that did not list `server.game.telemetry.passphrase` under its startup settings although
   USER.cfg set it, "so the profile value may be the one that counts". The page now names the
   source that worked, so one Windows check settles it (How to check, step 3).
2. Whether the game strips quotes or a trailing `; comment` from the USER.cfg passphrase.
3. Whether 5.0 LIVE starts the service **without** `GRPC_CLIENT_SERVER_ENABLED` (the owner's own
   log always had it set). The page's Game.log notes help a user find out.
4. Whether the address line's host is ever `localhost` or `[::1]` (handled if so).
5. That a game that moved off 2942 writes the moved port in its address line (assumed; the
   probe list covers 2943 to 2945 either way).
6. The Windows fixes above on a real Windows PC (nobody here runs Windows).
7. The gRPC codes of the game's "Too many wrong telemetry passphrases" and "has no passphrase
   yet" answers (both recognised by message text, whatever the code).
8. That the game cannot read a UTF-16 `USER.cfg` (the app says so; not tested on a game).
9. The 1 MiB head limit: where the address line sits in a real Windows `Game.log` (How to
   check, step 1).

## How to check on a Windows PC (owner)

1. Start the game with only the `USER.cfg` line (no launcher variables). Open the channel's
   `Game.log` (for example `...\StarCitizen\LIVE\Game.log`) and look near the top for
   `[User CFG ] server.game.telemetry.enabled=true`, then for
   `[sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:<port> [Insecure]` (note its line
   number: the app reads the first 1 MiB), and note any `[Env Var  ] GRPC_CLIENT_SERVER_` lines.
   Note which build this is (Store or installer).
2. Open Live telemetry. Under the waiting hero the page should say
   "Dialling 127.0.0.1:<port> (from the game's log)." and
   "Launcher port variable: not set (game default 2942)." (or what step 1 showed).
3. If the game refuses the passphrase, the page says "The game refused the passphrase", the
   "Game running" step shows running, and it lists the sources tried. Open the game's
   Options > Comms, type the passphrase into the page's field, press Use: it should connect
   within about 10 seconds. Press Stop, Start: the field is empty again and the typed one is
   gone (it connects again only if a file holds the right one). Once connected, note the line
   "Passphrase that worked: ..." (UNVERIFIED item 1). To settle it: put a deliberately
   different `server.game.telemetry.passphrase` in USER.cfg, restart the game, and note which
   source the page says worked.
4. If the `USER.cfg` echo is there but no address line: the page says the game did not start
   the service. Try `setx GRPC_CLIENT_SERVER_ENABLED 1`, quit the launcher from the tray,
   start again, and report whether the address line appears (UNVERIFIED item 3).
5. Make `USER.cfg` read-only (Properties) and switch Live telemetry to Off: the error names the
   Read-only attribute.
6. Port notice: set Settings' Port to 2950 while the game serves on its own port. The page
   shows the notice and still connects on the log's port; Keep 2950 makes it dial 2950 (no
   answer, expected) and the notice goes; Use <port> saves it and connects at once.
7. Remember passphrase: turn it on, type a wrong passphrase first: nothing is remembered. Type
   the right one: once it connects it is remembered. Restart the app: it connects without
   typing and says "remembered on this PC". Credential Manager lists `starorg-codex` /
   `telemetry-passphrase` (never open the value). Forget removes it.

## Terms check (facts only)

The game maker's developer terms for tools that connect to the telemetry service say, in short:
free only; mark the tool as unofficial; only player-initiated actions (a telemetry update must
never trigger a gameplay action by itself); telemetry stays on the player's device, no pooling
across players; incidents reported within 24 h. Where this app stands, from the code:

- **Free**: MIT licence; the Store listing says "Price: free; no in-app purchases"
  (`docs/store-listing.md`).
- **Unofficial**: README, the Store listing and the app's legal line (`app/src/lib/legal.ts`)
  say "an unofficial Star Citizen fan project, not affiliated with ...".
- **Player-initiated actions**: `TriggerGameAction` goes out only from a button press on the
  Live telemetry screen ("Metrics + actions" chosen, dangerous actions confirmed every time),
  or from the telemetry bridge's `POST /api/trigger` when its own switch "Allow key presses
  from the bridge" is on (off by default). No alert rule or automation presses an action:
  alerts only show toasts, tones or speech. The bridge lets any local program press
  allowlisted actions. **Owner's reading (2026-12-20)**: a press from the local bridge (a
  Stream Deck key, a script on the player's PC) counts as player-initiated.
- **Stays on the device**: the stream, history, alerts and recordings stay on the PC; the
  telemetry bridge serves loopback only. The **telemetry relay** (send chosen live data to an
  org's relay) is in every shipped build since 2.0, off by default: nothing is sent until the
  user sets it up and starts it. Used, it sends telemetry off the PC and pools it across
  players. **Decided
  (owner, 2026-12-25)**: it ships, as a risk the owner accepts until the question is
  answered ([party spec](relay-party-fleet.md), "Accepted risk").
- **Incidents within 24 h**: no process for this is written down in this repo
  (`SECURITY.md` covers vulnerability reports). **Owner's choice (2026-12-20)**: no incident
  process will be written.

## Owner questions

1. ~~Precedence~~ answered 2026-12-20: the port notice (Port, above).
2. Game.log: reading the startup block for the port whenever Live telemetry is on, independent
   of "Read Game.log events". Keep, or tie it to that switch (the page would then say "port
   unknown: Game.log reading is off, using <port>")?
3. ~~Remember a typed passphrase~~ answered 2026-12-20: opt-in, built (Passphrase, above).
4. Terms check, answered 2026-12-20: bridge presses count as player-initiated; no incident
   process. The relay: answered 2026-12-25, above.
