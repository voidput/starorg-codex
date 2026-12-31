---
title: "Squads from the relay in the team parts (2.2)"
tags: [docs, plans, specs]
status: done
updated: 2026-12-26
---

# Squads from the relay in the team parts (2.2)

Owner ask, approved for 2.2 (2026-12-26): read the relay's squads and use them in the team parts.
Builds on [party and fleet](relay-party-fleet.md) (its section 15.4 said "Squads. Later; nothing here
blocks them"): the same model, caps, privacy class and parts. Read only: the app never writes the
topic and sends nothing new.

## 1. On the wire, as found (sc-tel-relay `origin/main`, 2026-12-26)

`docs/protocol.md`, Topics: "Squads (the Fleet view's grouping) are the shared topic `squads`:
`s:<slug>` entries `{"kind":"squad","name":"Alpha","type":"command|flight|ground|support|logistics","parent":"<slug>"}`
(`parent` empty for top level) and `m:<slug of member name>` entries
`{"kind":"member","name":"<member name>","squad":"<slug>","lead":true}`, written with the 7-day TTL and
put again by the web UI before they run out. Editing them needs `targets`. These shapes are UI
conventions, not something the relay checks."

The web UI (`src/index.html`, `squadModel`):

- skips an entry past its `exp`, without an object `data` or without a non-empty string `name`;
- a squad: the id after `s:`, `name` cut to 40, `type` one of the five else `flight`, `parent` a
  string else top level; a missing parent or a loop makes the squad top level;
- a seat: keyed by `data.name` (the member name the room shows), `squad` a string, `lead === true`;
  one lead a squad (the UI clears the others when it sets one); a seat whose squad is gone is "Unassigned";
- order: depth first from the top, siblings by type (command, flight, ground, support, logistics),
  then by name; hues by type (command gold, flight sky, ground green, support rose, logistics violet);
- `slug(s)`: lower case, runs outside `[a-z0-9_.-]` to `-`, trimmed of `-`, 62 at most.

The relay itself checks only what any shared entry gets: id `[A-Za-z0-9_.:-]{1,64}`, 4 KB of `data`,
1024 entries a topic, 128 per account, a TTL. Anyone with `targets` may write any shape, and the
shape may change: nothing here is promised stable (the relay's `ideas.md` still lists "a squad label
the Codex app can read").

The topic reaches the app as every topic does: in `snap.topics` and in `put` / `del`, on the socket
the app already receives on (See my team). No subscription is asked for, and with See my team off
nothing is received.

## 2. The model (`crates/starorg-relay/src/team.rs`)

```rust
pub struct Squad { pub id: String, pub name: String, pub kind: SquadType /* "type" */,
                   pub parent: Option<String>, pub depth: u8 }
pub enum SquadType { Command, Flight, Ground, Support, Logistics }
// Team gains:   squads: Vec<Squad>   (Fleet view order, at most SQUADS_SHOWN)
//               my_squad: Option<String>
// Member gains: squad: Option<String>, lead: bool
```

| Rule | Value |
|---|---|
| Entries read from the topic | the relay's 1024; `data` over 1 KiB is skipped unread |
| Squads held / shown | 32 / 16. Held: first come (a `snap` in its order, then `put`s); a new id past 32 is ignored until one goes. Shown: the first 16 in order |
| Seats held | 128 (twice a full room), first come |
| Squad id | the entry id after `s:`, by the relay's id rule, not empty |
| Squad name | trimmed, control characters dropped, an invisible format character shown as U+FFFD (as a member name), whitespace runs as one space, 40 characters; empty: the squad is skipped |
| Type | one of the five; anything else, or none: `flight` (the web UI's rule) |
| Parent | a held squad's id; missing, itself, or a loop anywhere up its chain: top level |
| Seat | `name` by the member-name rule (`normalize_label`), `squad` a string, `lead` only `true` |
| Seat to an unknown or unshown squad | the member is in no squad |
| A member in two squads | two seats whose names normalise the same: the one whose entry id is `m:` + `slug(name)` wins, else the smallest id |
| A seat for someone not in the room | held (within the cap), never shown; it counts once they join |
| Lead | at most one a squad: the first by name among those marked |
| Expiry | an entry whose `exp` has passed by the relay clock counts as gone |
| Topic absent or empty | no squads: every part draws as before |

Unknown or broken data never fails the team: the member is in no squad. A `del` of an `s:` or `m:`
id removes it; a `put` replaces it whole. Nothing of the topic but these fields is kept: no `kind`, no
author, no other field. `Debug` of `Team` adds the number of squads only.

Order inside the parts: the client's party order is kept within a squad. The fleet's own order (by hull)
is kept within a squad, squads in Fleet view order, no squad last.

## 3. Privacy class

Squad names and seats are teammates' data (relay-party-fleet.md section 8): over the game and in the
player's own windows only. A stream gets its teammates through `overlay/panels.rs` `stream_team`, an
allowlist without `squads`, `my_squad` and a member's `squad` / `lead`, also with that source's
Teammates switch on (a test); `panel_overlay.rs` keeps only the three options of a party and the
`squad` part's own fields (the in-game overlay uses the same projection and asks `relay_team` for the
whole team). LAN view, the bridge, the MCP
server and the CLI get no team at all, as before. Alerts keep their fixed words: no name and no squad
goes into an alert (section 6.3 there). The Need help part names the caller, and adds the squad.

## 4. The parts

**Party list**, three options, stored in the element like `hide_me` (TS parser, Rust
`panel_overlay.rs`, fixtures, the MCP guide). Older builds drop them and draw the flat list.

| Field | Default | Label in the editor |
|---|---|---|
| `squads` | on (absent: on) | Group by squad (the fieldset's hint: when the room has squads; a strip has no headings) |
| `my_squad_first` | on (absent: on) | My squad first: "Your squad at the top; when rows run short, the other squads fold to one line each." |
| `my_squad_only` | off | My squad only: "Only your squad's members. In no squad, the part says so." |

- Headings: the squad's name, its type as a word and as a tick in the type's colour (command
  `--look-warn`, flight `--look-accent`, ground `--look-ok`, support `--look-heading`, logistics
  `--look-muted`: the word is always there, so colour is never the only cue), and the count (made by the client over the whole room, not the 12 rows).
  Members without a squad come last under "No squad".
- Fit (`fitGroups`): a heading is as high as the "+N more" line. When the part is short, the other
  squads collapse to one line `Bravo · flight 5: 1 down`, the last first; a member who is down, downed
  or dead stays listed under a collapsed heading. Still short: rows of members who are well go from the
  end, the other squads' before mine, then any row, then whole groups; "+N more" counts the rows taken
  (a collapsed squad's well members are said by its line, not counted). So who is down is the last to go.
- Header: `PARTY 9` stays; grouped and at least 24 label widths wide: `PARTY 9 · ALPHA 4`.
- My squad only, in no squad: the part reads "You are in no squad".
- `hide_me` leaves my row out as before; my squad's heading stays.

**Party strip, fleet list**: a tick in the squad's colour before each member or ship (with the squad
name in its words for a screen reader), ordered by squad as above; no headings. The strip follows My
squad first / only and `hide_me`. The fleet list goes by squad in the relay's order; the fleet strip
keeps its three worst hulls in hull order.

**My squad** (new element `squad`, built-in panel `builtin-my-squad` in the Team group): the squad's
name and type, "reports to `<parent name>`", the lead, members up and down. Empty: "You are in no
squad", "This room has no squads", or the link's own empty text. Usable over the game; a stream and a
device draw it as the other team parts (stream: only with Teammates on, then without squad data, so it
reads "Not shown on a stream").

**Need help**: a call reads `Ibis · Alpha`.

Made-up squads in `SAMPLE_TEAM` (Alpha command, Bravo flight under it, Charlie ground) so the editor,
arranging and MCP pictures show them.

## 5. What a relay change does

| Change | The app |
|---|---|
| The topic renamed, or squads moved elsewhere | no squads; flat lists |
| Another id prefix or field name | those entries skipped; flat lists |
| A new type | read as flight |
| Seats by account id instead of name | no member matches: everyone in no squad |
| Longer names | cut at 40 |

## 6. Tests

- `team/tests.rs`: each row of section 2's table (caps, cleaning, unknown type, missing parent,
  self parent and a loop, two seats, a seat for someone away, expiry, `del`, more squads than held and
  shown), the order, a stuffed topic leaks nothing else (the `FORBIDDEN` pattern).
- `designerteam.test.ts`: grouping, my squad first and only, `hide_me`, fit with headings and collapse,
  down rows from a collapsed squad, header text, strip and fleet order, the My squad part's states.
- Sinks: `overlay/panels_tests.rs` `teammates_wait_for_their_switch`: no squad, lead or squad name in a
  stream's team with Teammates on; `panel_overlay.rs` keeps the options and the `squad` part only with
  the switch; LAN sends the `squad` part as its place alone, like the other team kinds (a device says
  "Not shown on this device"); its exhaustive field test knows the options.
- MCP: the guide lists the options and the new element; a draft with them has no finding.
- Renders: `req-squad-*.png`.
