---
title: Party and fleet view on the relay
tags: [docs, plans, specs]
status: active
updated: 2026-12-27
---

# Party and fleet view on the relay

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). **Target: 2.2** (owner, 2026-12-25; it was 2.3).
Tracking issue: to be created. Builds on the [telemetry relay](telemetry-relay.md), the
[panel designer](v2-panel-designer.md) and the [overlay designer](overlay-designer.md).

Not in this job: the window over the game itself
([#179](https://github.com/voidput/starorg-codex/issues/179), a separate trial decides it,
[navigation spec](nav-game-overlay.md)), squads, and any change to the relay.

**2026-12-25 (owner).** In 2.3 the relay is a plugin the user installs
([relay plugin](relay-plugin.md)). The four parts, the alerts and every rule of sections 8 and 14
stay in the app. What changes: the team comes from the plugin as a typed, capped message that
the host rebuilds ([plugin sandbox](plugin-sandbox.md), section 10), so the host now holds the
one validated copy in memory ("the host keeps no copy" in section 8 no longer holds); without
the plugin the parts read "Needs the Telemetry relay plugin". Sections 4 and 5 describe code
that moves to the plugin's repository.

**As built (2026-12-27, on `local/2.2`):** steps 1 and 2 of section 13 are merged: receiving the
room, See my team, life state, Need help, and the party, fleet, target and need help parts
(squads and a My squad part came on top). Over the game and on a stream the team parts draw
nothing while the team is empty: while the room is not live, while a part has nothing to show,
and while a party or fleet lists nobody but the player (`app/src/lib/designer/team.ts`,
`teamHidden`; a help part with its key stays). Left: only the owner's in-game checks of
section 6.5 (downed, revived, dead, dead in a ship).

## 1. What the player gets

Four designer parts that show the team in the player's relay room:

| Part | Shows |
|---|---|
| **Party frames** | Each teammate: state, name, ship or "On foot", hull and shield or health |
| **Fleet list** | The same people as a list, worst hull first |
| **Called target** | The room's priority target, who called it and when |
| **Need help** | Teammates who pressed Need help, with their place and the time left |

They go on any panel: this window, a cockpit display and, later, the window over the game. On a
stream overlay they stay empty until that overlay's own switch is on.

## 2. Facts this rests on (checked against the code, 2026-12-25)

- **The relay needs no change.** `role:"pub"` with `"recv":true` sends and receives on one
  socket; `role:"view"` only receives (`sc-tel-relay` `docs/protocol.md`; `src/lib.rs`:
  `recv = name.is_none() || hello.recv`). Today the app sends `hello` without `recv`
  (`crates/starorg-relay/src/protocol.rs` `hello_json`) and never parses what comes after
  `welcome` (`publisher.rs` `pump`: `Some(In::Text(_)) => {}`).
- `snap` replaces the whole picture. `state`, `bye`, `room`, `put` and `del` update it. Ops are
  stamped by the relay (`ts`, `now`: relay clock, milliseconds). A `state` op carries `member`
  and `by`; `snap.members` is keyed by member name and carries no `by`.
- A room holds at most 64 members and 2 MB, so a `snap` can pass 2 MB. The app's inbound cap is
  1 MiB today (`MAX_INBOUND`).
- The relay closes a socket it has heard nothing from for 70 s. Pongs count. The pump already
  reads all the time and pings every 45 s, so a `view` socket stays up as it is.
- What a teammate's app publishes is the allowlist in `crates/starorg-relay/src/filter.rs`:
  kind `frame` (ship class, hull, shield, fuel; flight; pilot health, oxygen, heart rate, crew
  role; `shared`, the groups sent), kind `signals` (`own_ship.display`, `zone.text`,
  `armistice`), kind `session` (`system`).
- The room's host is `room.owner`, an account id. The priority target is `room.priority`,
  `{topic, id, by, name, ts}`, pointing at one topic entry.
- The signal catalogue is a fixed table (`crates/starorg-signals`), read by every sink.

## 3. Decisions

| # | Decision |
|---|---|
| D1 | **See my team** is its own switch, off, apart from sharing: `[relay] team`. |
| D2 | Three connection modes, set by the host, fixed for a connection: publish (as today), publish and receive (`recv:true`), view (`role:"view"`). A change of mode is a stop and a new connection. |
| D3 | Team data is a **separate feed**, not signals (section 7). |
| D4 | Team data stays in RAM, in Rust and in the windows that draw it. No log, Activity line, diagnostics report, recording, LAN view, bridge route or MCP tool ever holds it. |
| D5 | What a teammate or the relay sends is untrusted. Rust parses it by allowlist into a typed model with caps; everything else is dropped while parsing. |
| D6 | At most 12 members shown, 64 held. |
| D7 | A member's **life state** (ok, downed, dead, or down when the two cannot be told apart) is a new field of the pilot group (section 6). |
| D8 | Need help is its own member state kind, `help`, sent only by a press. Place name only. |
| D9 | Team alerts use the alert path with fixed words and never leave this PC's own windows. |
| D10 | Seeing the team needs the same conditions as sharing (Live telemetry on, a live game stream, the plugin on, address, room, door, sign-in), except the sharing switch and a data group. See Open 1. |

## 4. The connection (`crates/starorg-relay`)

### 4.1 Modes

```rust
// protocol.rs
pub enum Mode { Publish, PublishReceive, View }
```

`PublisherConfig` gains `mode`. `hello_json` takes it:

| Mode | hello | Sends `state` | Parses what it receives |
|---|---|---|---|
| `Publish` | byte for byte today's (`role:"pub"`, no `recv`) | yes | no, as today |
| `PublishReceive` | today's plus `"recv":true` | yes | yes |
| `View` | `role:"view"`, no `name`, no `recv` | **never** | yes |

No mode sends `create`. In `View` the selection, frames, signals, session and help inputs are
ignored: the socket carries the hello, pings and the close frame, nothing else.

The host picks the mode (`app/src-tauri/src/relay.rs`):

| Sharing started and a group sends | See my team | Mode |
|---|---|---|
| yes | off | `Publish` |
| yes | on | `PublishReceive` |
| no | on | `View` |
| no | off | no connection |

`mode` becomes part of `RunKey`. So every change of it goes through the stop that exists
(`stop_locked`, `change_stopping`): the old socket is closed and its hello gate shut before the
new one starts. Stop sharing with See my team on ends the publishing connection and starts a
`View` one; the member card is gone at the relay (`bye`) before the view hello goes out.

### 4.2 Receive state machine

Per connection, in the pump, only in the two receiving modes:

| State | Enters on | Does |
|---|---|---|
| `Connecting`, `Waiting` | as today | nothing received is kept |
| `Welcomed` | `welcome` | Keeps `name` (own member name, the publishing modes only). Team link is `connecting`. A `welcome` whose `caps` lack `recv`: link is `unsupported`, nothing more is parsed. Only `PublishReceive` looks at `caps`: a view always receives. |
| `Live` | first `snap` | The picture is replaced. Link is `live`. |
| `Lost` | the socket ends | The picture is kept, link is `lost`. Rows go stale by the clock, looked at once a second and told whatever the publisher waits for (backoff, lobby, sign-in). The next `snap` replaces all of it. |
| gone | the `Publisher` is stopped or dropped, or the relay turned it away (kicked, refused, replaced) | The picture is cleared before the drop returns, or before the state is told. |

Ops while `Live`:

| Op | Effect |
|---|---|
| `snap` | Replace members, host, priority and target status. Set the clock from `now`. Empty the "left" list. |
| `state` | Kinds `frame`, `signals`, `session`, `help` only: replace that kind for that member (never merged with the old value). A new member is added while fewer than 64 are held. `by == room.owner` sets the member's host mark. |
| `bye` | Remove the member; keep its name in the "left" list for 60 s (12 names at most). |
| `room` | Keep `owner` and `priority` only. A changed owner clears every host mark; marks come back with each member's next `state` (5 s at most, the publisher's heartbeat). |
| `put`, `del` | Only the entry `(priority.topic, priority.id)`: keep or clear its status word. Every other entry is dropped unread. |
| anything else (`ping`, `error`, `log*`, `invite*`, `time`, unknown) | ignored |

An op before the connection's first `snap` is dropped.

**Clock.** The relay clock is estimated as `snap.now` plus the local monotonic time since that
`snap` arrived. All `state.ts` together may move it forward by at most 5 s per `snap`. Ages (stale, life, help,
target) are relay time against this estimate, never the PC's wall clock.

**Stale.** A member whose newest `frame` is older than 15 s (three missed heartbeats), or who
has had no `frame` for 15 s since first seen, is stale.

**Reconnect, backoff, close codes, token renewal, the hello gate:** unchanged. A receiving
connection counts as held the same way.

**Inbound size.** `Publish` keeps the 1 MiB cap. The receiving modes take 4 MiB (a room is
2 MB at most). A larger message ends the connection as lost, then the backoff.

### 4.3 The guarantees that must still hold

Each has a test today (`publisher.rs` tests, `tests/publisher_ws.rs`,
`app/src-tauri/src/relay/tests.rs`); each gets a twin for `PublishReceive` and `View`:

- A publisher stopped or dropped while connecting never says hello.
- Once a drop returns no hello is still to go out.
- Stop sharing, Sign out, the plugin off, Live telemetry off, a changed address, room, name or
  password, and app exit drop the connection at once, before any keyring wait.
- A token goes only to the relay it is bound to.
- New for this feature: **See my team off** drops a `View` connection at once and restarts a
  `PublishReceive` one as `Publish`; **after any stop the team picture is empty** in the crate,
  in the host and in `relay_team`; Sign out with See my team on leaves no connection.

## 5. The team model and its caps (`crates/starorg-relay/src/team.rs`)

Parsing uses typed `serde` structs. Unknown fields are skipped by the deserializer and never
built into a value. The members map is read by a visitor that keeps the first 64 names and
counts the rest. `snap.topics`, `room.people`, `room.waiting`, `perms`, `invites`, `logs`, other
state kinds and every unknown field are never stored. From `snap.topics` only the one entry
the priority points at is looked at, and only its `data.status`.

```rust
pub struct Team {
    pub link: TeamLink,            // Off | Connecting | Live | Lost | Unsupported
    pub me: Option<String>,        // own member name (publishing modes only)
    pub count: u32,                // members the relay named, capped at 64
    pub members: Vec<Member>,      // at most 12, party order
    pub fleet: Vec<u8>,            // indexes into `members`, fleet order
    pub target: Option<Target>,
    // Pulses (downs, deads, helps: counters that only go up) are asked for apart: no window gets them.
}
pub struct Member {
    pub name: String,
    pub me: bool,
    pub host: bool,
    pub row: Row,                  // Ship | Foot | NotShared | Waiting | Stale | Left
    pub life: Option<Life>,        // Downed | Down | Dead
    pub life_age_s: Option<u32>,
    pub stale_s: Option<u32>,
    pub shared: Shared,            // ship, pilot, flight, location
    pub ship_class: Option<String>,
    pub ship: Option<String>,      // display text
    pub hull: Option<f32>,         // 0..=1; None is "not known", never 0
    pub shield: Option<f32>,
    pub fuel_h: Option<f32>,
    pub fuel_q: Option<f32>,
    pub health: Option<f32>,       // current / max
    pub oxygen: Option<f32>,
    pub place: Option<String>,
    pub system: Option<String>,
    pub armistice: Option<bool>,
    pub help: Option<Help>,        // age_s, left_s, place, system
}
pub struct Target { pub id: String, pub status: Option<TargetStatus>,
                    pub by: Option<String>, pub age_s: u32 }
```

| Field | Read from | Rule (else the field is `None`) |
|---|---|---|
| member name | the map key, `state.member` | relay label rule, each invisible format character shown as U+FFFD (removing it would let two names look the same); else the member is dropped |
| `shared` | `frame.shared` | array of at most 8 strings; only `ship`, `pilot`, `flight`, `location` count. No `shared` at all (an older app) reads as everything shared |
| `ship_class` | `frame.vehicle.state.class_name` | ASCII without spaces, 64 bytes, entity suffix stripped |
| `ship` | `signals.own_ship.display` | text, 48 characters, no control or format characters; used only while the frame has a vehicle |
| `hull`, `shield`, `fuel_*` | `vehicle.state.health`, `.shields.level`, `.flight.instruments.*_fuel` | finite, -0.001 to 1.001, clamped to 0..=1 |
| `health`, `oxygen` | `actor.vitals.*.{current,max}` | finite, `max` above 0 and at most 10 000, `current` from 0 to `max` |
| `life`, `life_age_s` | `actor.life.{state,age_s}` | `downed`, `down` or `dead`; age 0 to 86 400 |
| `place`, `system` | `signals.zone.text`, `session.system` | text, 64 and 32 characters |
| `armistice` | `signals.armistice` | bool |
| `help` | kind `help` (section 9) | `v` is 1, `ttl_s` 30 to 300, not yet expired by the relay clock |
| `target.id` | `room.priority.id` | the relay's id rule (`[A-Za-z0-9_.:-]`, 64) |
| `target.status` | that entry's `data.status` | `hostile`, `friendly`, `priority`, `neutral` |
| `target.by` | `room.priority.name` | as a member name |

One kind's `data` larger than 16 KiB is dropped (ours is a few hundred bytes).

**Row state**, first match: `Left` (in the "left" list), `Stale`, `Waiting` (no `frame` yet),
`Ship` (ship shared and the frame has a vehicle), `Foot` (ship shared, no vehicle; or ship not
shared and pilot shared), `NotShared`. A stale or left row carries no old values, only its name.

**A destroyed ship never keeps its hull.** Each `frame` replaces the last one whole, so a frame
without a vehicle has no hull, no shield and no ship name: the row reads On foot, a life state,
or stale. `own_ship.display` from Game.log outlives the ship and is ignored without a vehicle.

**Receiver's own fallback.** A member with pilot shared, `health` at 0 and no `life` field (an
older app) reads `Down`, with the time since this PC first saw it.

**Order.** Party: downed and down, then dead, then own row, then by name; who left comes last. Fleet: downed and
down, dead, then in a ship by hull (lowest first, unknown hull last), on foot, not shared,
stale, left. The 12 shown are the first 12 of the party order, so nobody who is down drops off
the end.

**Account ids.** The model stores no account id for a member. The crate holds one id, the
room owner's, to compare with `state.by`. Own id comes from the token as today.

## 6. Downed and dead

### 6.1 Evidence

| Source | What it shows |
|---|---|
| Owner, LIVE 5.0.205, 2026-12-25, on foot, 20 Hz, went down on purpose | Health 38, 27, then **0 and it stays 0** while incapacitated. Locomotion stays on foot, game state in game, oxygen full, heart rate falls from about 120 to about 60. **No `ACTOR_DOWNED`** in the event list (which did carry `ACTOR_LEAVE_SEAT` earlier in the session). Game.log: the toast "Standby, Local Emergency Services Are En Route" at the moment of going down. |
| The same session, 41 s later | No revive. The actor is missing from the frame for 0.7 s, comes back with health 100 in an armistice zone; Game.log `Spawned!`. The frames carried **no event at all** through this: no `ACTOR_DEAD`, no `ACTOR_RESPAWN`. |
| Recordings of 2026-11-21 (older build) | `ACTOR_DOWNED` once alone: health 96 to 0 in one frame, 0 for 80 s, then 100. `ACTOR_DEAD` once in a ship: health 0 two frames before `ACTOR_LEAVE_SEAT` + `ACTOR_DEAD`, heart rate falls to about 32, health 100 after 72 s. Once both events in one frame. `ACTOR_RESPAWN` never seen. |
| sc-telemetry's Game.log catalogue, "Death and respawn" | The corpse item burst names no owner and also fires for other players' bodies. The emergency toast was listed under death; it now came with an incapacitation. |

So: **health 0 means down or dead, not dead.** The two events exist in the protocol but the
current build did not send them. Nothing in the frame told an incapacitated player from a dead
one in the current build.

### 6.2 The player's own life state (`crates/starorg-telemetry/src/life.rs`, new, pure)

```rust
pub enum Life { Ok, Down, Downed, Dead }
pub struct LifeTracker { /* state, since */ }
impl LifeTracker {
    pub fn frame(&mut self, frame: &Value, now_s: f64) -> Life;   // actor, health, events
    pub fn spawned(&mut self);                                     // Game.log Spawned, Respawned
    pub fn reset(&mut self);                                       // the stream ended
    pub fn life(&self) -> Life;
    pub fn age_s(&self, now_s: f64) -> Option<u32>;
}
```

| From | To | When |
|---|---|---|
| any | `Dead` | the frame carries `ACTOR_DEAD` (it wins over `ACTOR_DOWNED` in the same frame) |
| `Ok`, `Down` | `Downed` | the frame carries `ACTOR_DOWNED` |
| `Ok` | `Down` | an actor is in the frame, `health.max` is above 0 and `health.current` is 0, for 0.5 s |
| `Down`, `Downed`, `Dead` | `Ok` | health above 0; or `ACTOR_RESPAWN` or `ACTOR_SPAWN`; or Game.log `Spawned` / `Respawned`; or no actor in the frame for 60 s; or the stream ended |

- Labels: `Downed` is **INCAPACITATED**, `Dead` is **DEAD**, `Down` is **DOWN**.
- **`Dead` is never set from health.** Only the game's own event sets it. With the current
  build that means rows read DOWN until the owner's checks find a better sign.
- An event upgrades `Down` to `Downed` or `Dead` and keeps the time it began. `Downed` to `Dead`
  starts the time again.
- A missing actor holds the state (the respawn showed a 0.7 s gap), up to 60 s.
- The fallback counts in a seat too. It was seen on foot three times and in a seat for two
  frames before a death. A pilot at health 0 must not keep showing a healthy ship row.
- **Never an input:** corpse bursts, vehicle destroyed lines, heart rate, the emergency toast.
- Revive and respawn both clear by "health above 0". That is the only rule seen to hold in
  every recording.

The tracker lives in the relay host's state, is fed from `RelayFeed::Frame` (the raw frame:
`actor.vitals.health`, `events[].type`) and a new `RelayFeed::Spawned` from the Game.log reader's
`Spawned` and `Respawned` events (30 s old at most, so a log read from its start clears nothing), and is reset at `RelayFeed::Ended`. It runs whether sharing
is on or not, so sharing started while down sends the right state.

### 6.3 On the wire

The host writes `actor.life` into the frame copy it hands to the publisher; the allowlist
does the rest:

```rust
// filter.rs FRAME, pilot group
f(Pilot, &["actor", "life", "state"], Enum),   // "downed" | "down" | "dead"; absent: ok
f(Pilot, &["actor", "life", "age_s"], Num),    // whole seconds since it began
```

- Sent only with the **pilot** group on **and See my team on**: with the switch off, sharing sends
  exactly what it sent before this feature. Such a member's health of 0 still reads DOWN at the
  others (section 5). It shows in the group's field list, in the preview of
  the next frame and on the privacy page without more code (`Group::fields`).
- **Never sent:** the killer, a weapon, a place, a cause, a damage type. No table names them.
- The sender holds the state and sends it with every frame (once a second while it lasts, at
  least every 5 s), so a member who joins late gets it in `snap`.
- Leaving and rejoining: the tracker outlives the connection, so the state is sent again. A
  restarted app starts at `Ok` and finds `Down` again from health 0.
- The relay's web page ignores the field (unknown fields are ignored both ways).

### 6.4 On a row

- The row's value bars are replaced by the word, an icon and the time since
  (`m:ss`, then `h:mm`). The member moves to the top (section 5, Order).
- **Downed or down raises an alert** for the others, **dead does not sound**:

| Rule | Fires on | Words | Sound |
|---|---|---|---|
| `team_down` | a teammate goes from ok to downed or down | "Teammate down" | critical |
| `team_dead` | a teammate goes to dead | "Teammate dead" | none |
| `team_help` | a teammate presses Need help | "A teammate needs help" | warn |

- Each has its own switch in the alert settings, under "Team (relay)". They are in
  `crates/starorg-telemetry/data/alerts.team.json` as event rules (`team_down`, `team_dead`,
  `team_help`), `verified: false`, cooldown 10 s, with an engine of their own. In
  `alerts.default.json` every reader of the rules (signals, bridge, overlay, packs) would have
  learned them. A build without the relay does not list them.
- The words are fixed. **No name, ship or place goes into an alert**: the panel shows who.
- Only a change seen live fires (a `state` op). What a `snap` already holds never fires, as
  with every other rule ("never on what holds when a stream starts"). Own row never fires.
- `Alert` gains `local_only` (set by the app for these three rules, like `sound_only` today):
  the alert reaches this PC's toast, Alerts panel and sound only. It is never pushed to the
  bridge hub (`BridgeHub::push_alerts`), the bus's `alert.*` signals (`SignalFeed::alerts`), a
  paired device (`lan/sounds.rs`), the stream overlay (`overlay/alert_text.rs`, `stream_plan`)
  or an Activity line. Step 1 greps every reader of `Alert` and gates each.

### 6.5 The owner checks in game (before 2.2 ships)

Run with the recorder on (frames with their `events`, and Game.log), 20 Hz:

1. **Get incapacitated once.** Does `ACTOR_DOWNED` arrive? Does health read 0 at once? Which
   Game.log lines come in that second?
2. **Be revived once** (a teammate with a med tool). What does health do: which value, how
   fast? Any event? Any Game.log line? This decides whether "health above 0" is the revive.
3. **Die once** (bleed out, or give up, after being down). Does `ACTOR_DEAD` arrive? Is there
   any change at the moment of death while health is already 0 (heart rate, the actor leaving
   the frame, a Game.log `[ActorState]` line)? That would let DOWN become DEAD.
4. **Die in a ship once** (ship destroyed while seated). Does the frame lose the vehicle in the
   same frame? Is health 0 while still seated, and for how long?

Until then `you_down`, `you_died` and the INCAPACITATED and DEAD labels stay unverified, and the
user guide says rows read DOWN in the current build.

## 7. How the team reaches the designer

| Option | Verdict |
|---|---|
| Fixed slots in the signal catalogue (`team.1.name`, ... 12 x 20 ids) | No. Every sink reads the bus; each would need a new refusal. Names are free text, so every slot is `Identity`. 240 ids for one feature, and the catalogue never shrinks. |
| One structured signal | No. The catalogue has no such kind, and a new kind touches every reader. |
| **A separate feed read by the new parts** | **Chosen.** Sinks that never ask for it never see it. Refusal is the default by construction, not by a list. |

Cost: rules ("Show when") cannot read team data. Each part has **Hide when empty** instead.
No `team.*` signal exists in 2.2.

The feed:

- The crate keeps the picture and counts its changes on a `watch` channel. The `Team` is built
  when it is asked for, so ages are right and no second copy waits anywhere.
- `RelayHost` looks for a change every 200 ms, keeps no copy, and emits the event `relay-team`
  **with no payload**: at most five times a second, and at every stop.
- A window that may draw the team calls `relay_team` and gets the contract type below.
  Ages are seconds at the moment of the answer; the page counts on from there.

## 8. Privacy class and how each sink refuses it

Class: **teammate data**. It is other people's data. It is held in RAM only: the crate's
picture (the host keeps no copy) and the page state of a window that draws it.

| Sink | How it refuses by default |
|---|---|
| Logs, Activity | The host writes only "seeing the team of `<relay host>`" and "stopped". `Team` and `Member` have no `Display`; their `Debug` prints counts only (as `Secret` does). |
| Diagnostics report | `relay_status` gains `team: { on, mode, link }`: no count, no member. `relay_team` is not part of the report. |
| Recordings, replay | The recorder reads the game stream. The team feed is not on it. |
| Signal bus, rules, plugins, lights | No team signal exists. |
| LAN view (paired devices) | `relay_team` is not a LAN route. `lan/screens.rs` sends the four kinds as their place alone (`kind`, `at`), no option and no label; the device draws "Not shown on this device". |
| Telemetry bridge, `/v2` | No route. `relay_team` is not in the bridge's lists. |
| MCP server, CLI | They do not link `starorg-relay` (existing rule) and have no tool for it. A cockpit draft may place the parts; it never reads their data. |
| Stream overlay (OBS) | `panel_overlay.rs` drops the four kinds unless that source has `teammates: true` (off by default, like `crime_stat`). Off: the part draws nothing and the editor says why. On: that source's stream, and only it, carries the projected team. |
| Display windows, the window over the game | Same PC, the player's own. They may call `relay_team` (`display-commands.json`). |
| Share files, codes, packs | A part stores only its options. The editor's preview uses made-up members. |
| Alerts | `local_only`, fixed words (section 6.4). |
| Relay | The app sends nothing about teammates. In `View` it sends nothing at all. |

Shown next to the switch and on the privacy page: seeing the team connects to the relay; the
room sees that you are online and your Discord id and name, as with sharing; what teammates
send stays in memory and is gone when you stop.

## 9. Need help

- **Sent only by a press** on this PC (threat model T8, T9): a hold of 0.6 s on the Need help
  key in the main window or a display window. Never by a rule, a signal, a link, MCP, a paired
  device or an overlay. A second press cancels.
- Needs a publishing mode (a `view` socket has no member card). Otherwise the key is off and
  says "Start sharing to call for help".
- Message, a member state kind, so the relay needs no change:

```text
pub -> {"op":"state","kind":"help","data":{"v":1,"ttl_s":120,"place":"<zone text>","system":"<system>"}}
pub -> {"op":"state","kind":"help","data":{}}        cancel, or the time is up
```

- `place` and `system` are the Game.log names the location group would send, cleaned by the
  same rule, sent with the press whether or not that group is on. The key's face says what
  goes out: "Need help - sends your place: `<place>`". Unknown place: the fields are left out.
  **No coordinates, ever**: no table reads any.
- Time to live 120 s. The receiver counts it from the relay's own `ts`, so a wrong clock or a
  sender that never clears cannot keep it up. The relay drops the kind at `bye`.
- At most one call every 10 s; taking it back is always allowed. `Kind::Help` is the fourth kind.
  A relay that allows only three kinds a member still works: the key is off there.
- Receivers: the Need help part, a mark on the member's row, and the `team_help` alert.

## 10. Config keys

| Key | Meaning | Default |
|---|---|---|
| `[relay] team` | See my team | absent (off); only `true` is written |
| panel overlay source `teammates` | team parts on that stream source | `false` |
| alert rules `team_down`, `team_dead`, `team_help` | their switches, in the alert settings | on (they fire only while See my team is on) |

`[relay] team` changes only through `update_relay_prefs`. A join link never sets it. Turning the
plugin off keeps it and stops the connection. Sign out turns sharing off as today and leaves
`team` set; with no sign-in nothing connects. It is turned off when the relay's address changes
and when a join link for another relay or room is accepted: nobody comes online in a new room by
a switch set for the old one.

## 11. App commands and contract types

`app/src-tauri/src/contract/relay.rs`, mirrored in `app/src/lib/contract/relay.ts`:

| Change | What |
|---|---|
| `RelaySettings.team: bool` | saved by `set_relay_settings` |
| `RelayStatus.team: RelayTeamStatus` | `{ on, mode: "off" \| "view" \| "pub_recv", link: "off" \| "connecting" \| "live" \| "lost" \| "unsupported" }` |
| `RelayPublisher` `connected.members` | still `null` (no count in the status) |
| command `relay_team` | answers `RelayTeam` (the model of section 5, snake case; `life`: `"downed" \| "down" \| "dead" \| null`; `row`: `"ship" \| "foot" \| "not_shared" \| "waiting" \| "stale" \| "left"`). Empty when off. Also `help: { ready, left_s, place, system }` for the key: whether a press would go out, the time left on the own call, and the names it carries. Main window and display windows only. |
| command `relay_need_help { on: bool }` | the press; refused without a publishing connection, or within 10 s of the last one. Answers `RelayTeam` |
| event `relay-team` | no payload |
| `RELAY_COMMAND_NAMES`, `display-commands.json` | gain the two commands |
| mock (`contract/mock_relay.rs`, `mock-relay.ts`) | a made-up team of nine in the room and one just gone, covering every row and life state |

## 12. The four parts in the panel designer

New element kinds: `party`, `fleet`, `target`, `help` (`ELEMENT_KINDS` goes from 31 to 35), in a
palette group of their own, **Team** (`PALETTE_GROUPS`). They bind no signal.

| Field | Parts | Values |
|---|---|---|
| `size` | party, fleet | `full`, `compact`, `strip` |
| `max` | party, fleet, help | 1 to 12 |
| `hide_empty` | all | draw nothing with no team, no target or no call. Always so over the game and on a stream (2026-12-26, `TeamFeed.quiet`, set by `DesignOverlayView.svelte` and `PanelOverlayApp.svelte`; `team.ts` `teamHidden`): there a part also goes while the link is not `live`, and a party or fleet that lists nobody but the player (or only rows that left). The help key keeps its part where it can be pressed; over the game and on a stream it cannot. Editor, arrange and previews draw the made-up team |
| `hide_me` | party | "Leave me out of the list" (2026-12-26, off when absent): the own row (`me`) is not listed. The header count stays the people in the room (you too); "+N more" counts the rows listed; alone, the empty line. Older builds drop the field and list you |
| `label` | all | the header word; default PARTY, FLEET, TARGET, NEED HELP |

- In the editor they draw made-up members; "live data" draws the real feed in this window.
- **Where it shows** gains a line per surface: this window and the cockpit display yes; a
  phone or tablet "Not shown on a device: teammates' data stays on this PC"; the stream
  overlay "Only with this source's Teammates switch on".
- Rust twins: `panel_overlay.rs` and `lan/screens.rs` (section 8).
- No buttons in `party`, `fleet` and `target`: an overlay lets clicks through. Leaving a room
  stays in the app. The `help` part has the Need help key on a pressable surface and draws as
  its list only elsewhere.

### 12.1 The look: ours, in the look's own tokens

The parts are drawn from the instruments the cockpits already have and take every colour, face
and shape from the page's look or theme. Nothing is fixed in the part.

**Header.** The label in `--look-heading` at `--look-label-size` (capitals if the look has
`caps`), then the count in tabular digits: `PARTY 5`, or `PARTY 12 of 15` past the cap. At the
right the link as a **lamp** in the look's lamp variant (`dot` or `tile`) with its word: LIVE,
LINK LOST, OFF. A hairline in `--look-edge` under it.

**A member, full rows** (two lines tall):

| Column | Drawn with |
|---|---|
| Rail, 3 px | Own row: `--look-accent` (in a palette look, the panel's accent). Other rows: none. |
| State lamp | The look's lamp. Shape carries the state: filled disc live, ring stale, dashed ring not shared, a cross left, a warning triangle downed or down, a skull dead. |
| Name line | Name in `--look-text`, weight 600. Own row adds the tag `YOU` in `--look-muted`. The room host has **our four-point star** (the star of the StarOrg mark, drawn as a path) after the name, in `--look-heading`; read aloud as "host". |
| Ship line | Ship name, or `On foot`, or `Ship not shared`, in `--look-muted`. |
| Values | One line a value: label, bar, number. In a ship `HULL` and `SHLD`; on foot `HEALTH`. |

**A value line** is our bar instrument: the label in `--look-muted`, six characters wide; the
bar on `--look-track`, with the start mark an empty bar keeps; then **always the number**,
percent, tabular digits, four characters wide, right-aligned (`  0%`, ` 87%`, `100%`).

| Value | Bar | Fill | At the level |
|---|---|---|---|
| Hull | the look's `bar` variant (`solid` or `segments`) | `--look-ok`; `--look-warn` at 50 % and under; `--look-danger` at 25 % and under | the tone mark "!" (outlined, then filled: `ToneMark`) and the words CAUTION, WARNING for a screen reader |
| Health | the same | the same tokens at 50 % and 30 % (the alert rules' own limits) | the same |
| Shield | ten segments, in every look | `--look-accent`, at every level. Never a tone colour. | none: the number says it |

- A look has no shield token and gains none: `checkLook` keeps its accent 20 apart from the
  three tones, and the segments tell a shield from a hull by shape.
- A real 0 % reads `0%` with an empty bar and its start mark.
- **Not shared is words:** `HULL not shared`, a dashed empty track, no number. Never `0%`.

**Life plate.** In place of the values: a tile with a 2 px edge, an icon, the word in the
heading face, always capitals, and the time since in tabular digits.

| State | Edge and icon colour | Icon | Word | Motion |
|---|---|---|---|---|
| Downed | `--look-danger` | pulse line (`activity`) | INCAPACITATED | the edge steps on and off at 1 Hz for 10 s; none under reduced motion or `motion: none` |
| Down | `--look-danger` | `triangle-alert` | DOWN | the same |
| Dead | `--look-muted` | `skull` | DEAD | none |

**Other rows.** Stale: `STALE 0:42` in `--look-muted`, no bars. Left: `DISCONNECTED`, gone after
60 s. Waiting: `Waiting for data`. Text is never dimmed by opacity (contrast must hold).

**Three sizes of the one design:**

| Size | A member is | Labels | Life |
|---|---|---|---|
| `full` | two lines | `HULL`, `SHLD`, `HEALTH` | the plate, full word |
| `compact` | one line: rail, lamp, name, star, ship (dropped under 280 px), then the values side by side | `H`, `S`, `HP` | icon, word (`INCAP` where the full one does not fit), time |
| `strip` | a chip in a row of chips: lamp, name (10 characters), two thin bars under it with their numbers | none; hull first, shield second | the chip takes the danger edge: icon, `DOWN 1:42` |

A strip that runs out of room ends in `+3`. Each chip, and each row on a see-through page, sits
on its own plate of `--look-surface` (kept at 60 % or more, the look's floor) with a
`--look-edge` hairline; numbers get a 2 px outline in `--look-bg` when the surface is under
80 %. So it reads over a bright and a dark game picture.

**Fleet list.** The same row parts as a list: lamp, name, ship, `HULL` bar and number, `SHLD`
number, place in `--look-muted`; `full` adds the two fuels as numbers; `strip` is the three
worst hulls as chips.

**Called target.** One plate: `TARGET`, the `crosshair` icon, the id in the heading face at the
look's value size, the status word (HOSTILE in `--look-danger` with the word; others in
`--look-text`), then "called by `<name>` 2:10" in `--look-muted`. None: "No target called".

**Need help.** A line a call: the `life-buoy` icon, name, place, and the time left as our
progress ring. The key (pressable surfaces only) is the look's button variant.

**Checks.** State is never colour alone: lamp shape, word and number each carry it. Text on
its plate composed over white and over black keeps 4.5:1 in every built-in look and theme (a
test). Names and places are drawn as text nodes, never as markup.

**Renders (step 2).** In the browser mock, with the existing render scripts
(`app/scripts/render-builtins.cjs` and its page under `app/scripts/render/`), at all three
sizes, over a light and a dark backdrop, with members in a ship, on foot, incapacitated, down,
dead, stale and not shared. Look at them, improve them, list the files in the report.

## 13. Build

### Step 1: crate and app backend (no UI)

1. `starorg-telemetry`: `life.rs` and its tests from the three recordings' shapes (made-up
   frames); `Alert.local_only`; the three rules.
2. `starorg-relay`: `Mode`, `hello_json`, `Kind::Help`, `filter.rs` `actor.life`, `team.rs`
   (wire structs, book, model, order, caps), the receiving pump, the 4 MiB cap, `watch_team`,
   `set_help`.
3. `starorg-core`: `RelayPrefs.team`.
4. `app/src-tauri`: `relay.rs` (mode, `RunKey`, the tracker, `actor.life` into the frame, the
   team copy, pulses to alerts, `relay_team`, `relay_need_help`, `relay-team`), `telemetry.rs`
   (`RelayFeed::Spawned`, `local_only` at each alert sink), `contract/relay.rs`, the mock,
   `display-commands.json`, `plugins/relay` (a state for seeing the team), `lan/screens.rs` and
   `designer/panel_overlay.rs` dropping the four kinds.
5. `app/src/lib/contract/relay.ts` and `mock-relay.ts` (types and fixtures only).

### Step 2: designer parts and settings UI

1. `lib/designer/panel.ts` (four kinds, parse, limits), `editor.ts`, `surfaces.ts`,
   `lib/designer/team.ts` (pure: rows, labels, tones, time text, sample team).
2. Elements `PartyElement`, `FleetElement`, `TargetElement`, `HelpElement` from one row
   component, in `customPanel.css` tokens only; `PanelBody.svelte`.
3. Settings: See my team in `RelayPanel.svelte` with its note, the pilot group's new field in
   "What is sent", the three alert switches, the plugin row.
4. A built-in panel "Party" and its place in a ready-made design.
5. The stream source's Teammates switch and its projection (`panel_overlay.rs`), last.
6. Renders (12.1), `docs/telemetry-designer.md`, `docs/user-guide.md`, `docs/privacy.md`,
   `docs/telemetry-alerts.md`, `docs/changelog.md`, [telemetry relay](telemetry-relay.md).

## 14. Tests that prove the privacy rules

All against made-up data, a channel link or the in-process server of `tests/publisher_ws.rs`.
No test contacts a real relay.

| Test | Proves |
|---|---|
| `hello_by_mode` | `Publish` is byte for byte today's hello; `View` has no `name`, no `recv`; none has `create` |
| `a_view_never_sends_state` | with frames, signals, a selection and a help press fed in, a `View` socket carries only the hello, pings and the close |
| `a_publisher_without_recv_parses_nothing` | `Publish` given a `snap` keeps an empty team |
| `a_stuffed_snap_keeps_only_the_allowlist` | a `snap` stuffed with contacts, topics, people, waiting, unknown kinds and unknown fields: the serialised `Team` contains none of the planted strings (the `FORBIDDEN` pattern of `filter.rs`) |
| `caps_hold` | 100 000 members, a 5 MiB message, 1 MB names, numbers out of range, NaN, control and bidi characters, a 20 KiB kind: 64 held, 12 shown, text cleaned, the rest `None` |
| `not_shared_is_never_zero` | `shared` without ship gives `hull: None`; a real 0 gives `Some(0.0)` |
| `a_destroyed_ship_keeps_no_hull` | a frame without a vehicle after one with: no hull, shield or ship name |
| `health_zero_is_down_never_dead` | tracker and receiver: health 0 gives `Down`; `Dead` only from `ACTOR_DEAD` |
| `one_frame_at_health_zero_is_nothing` | the receiver too waits 0.5 s of health 0 before `Down`, for a member whose app sends no life field |
| `a_member_cannot_keep_the_alert_sounding` | one pulse of a kind per member name in 30 s, over a leave and rejoin; the row still shows what holds |
| `life_clears` | health above 0, a spawn event, Game.log `Spawned`, 60 s without an actor, the stream ending |
| `corpse_bursts_are_not_a_death` | corpse lines and vehicle destroyed lines change nothing |
| `life_is_sent_only_with_pilot` | `frame_data` with pilot off has no `life`; `stuffed_frame` with a killer, weapon and place planted beside it leaks none |
| `help_only_by_a_press` | no path but `relay_need_help` sets it; a `View` refuses; the payload has exactly `v`, `ttl_s`, `place`, `system`; a planted position never appears |
| `help_expires_by_relay_time` | a call past its `ttl_s` by the relay clock is gone, whatever the PC clock says |
| `stale_by_relay_time` | 15 s without a frame by the relay clock; a wrong PC clock changes nothing |
| `the_team_needs_all_that_a_connection_needs`, `stop_sharing_ends_the_card_and_goes_on_seeing` | Stop sharing, Sign out, plugin off, See my team off, Live telemetry off, a changed address, the stream ending and app exit: `relay_team` is empty and `relay-team` fired |
| the stop tests of `publisher.rs`, run for each mode | the twins of section 4.3 |
| `status_and_logs_name_nobody` | `relay_status`, every Activity line, `Debug` of `Team` and the diagnostics text contain no planted member name, ship, place or target |
| `team_alerts_stay_local` | a `local_only` alert is absent from the bridge hub, the bus, LAN sounds and the overlay text; its text has no name |
| `sinks_refuse_the_parts` | `lan/screens.rs` and `panel_overlay.rs` drop `party`, `fleet`, `target`, `help`; with `teammates: true` only that source gets them |
| `only_two_windows_may_ask` | `relay_team` is in `display-commands.json` and in no LAN, bridge or MCP list; `starorg-cli` and `starorg-mcp` do not depend on `starorg-relay` |
| `a_change_is_told_without_the_team`, and the event names test in `tests_relay.rs` | `relay-team` carries nothing |
| TypeScript: `designerteam.test.ts` | labels, tones at the limits, `0%` against `not shared`, time text, order kept as given, text never as markup |
| contrast | every built-in look: part text on its plate over white and over black |

## 15. Open (recommended answer first)

1. **See the team without the game running?** Not in 2.2: D10 keeps one set of conditions and
   the room does not see you online just because the app is open. A commander without the game
   has the relay's web page.
2. **Names on a stream.** One switch per source shows the team as it is. A second choice,
   "Member 1, Member 2", can follow if streamers ask.
3. **A target's note.** Not read in 2.2 (free text by another person).
4. **Squads.** In 2.2: [relay squads](relay-squads.md).
5. **Better than DOWN.** After the owner's four checks (6.5).

## Accepted risk, and one switch to turn it all off

The game maker's [developer terms](https://github.com/cig-oss/starcitizen-sdk/blob/main/LICENSE)
(section 5) say to keep telemetry on the player's device and not to pool it across players. Whether a
group may share by choice has been [asked](https://github.com/cig-oss/starcitizen-sdk/issues/12) and
not answered. The owner accepted this risk (2026-12-25) and will turn the feature off if the answer is
no. Nothing here says the terms allow it.

So all of it (receiving, team data, need help) is behind the `relay` cargo feature and the relay
plugin's switch: one change removes sharing and party together. A build with
`--no-default-features` compiles and passes, and a saved design with party parts keeps their place
and reads "Not in this version". Check the question again before each release.
