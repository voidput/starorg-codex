---
title: Quantum floor (lowest altitude for quantum travel)
tags: [docs]
updated: 2026-12-22
---

# Quantum floor (lowest altitude for quantum travel)

How the Live cockpit's "QT min" line is worked out, where it shows, and what it does not know.
User-facing wording: [user guide, Live telemetry](user-guide.md#live-telemetry). Alert:
`qt_available` in [telemetry-alerts](telemetry-alerts.md). No game value is written here: every
number below is a made-up example unless it is the app's own setting.

## What the game says

Two global quantum rules live in the build's DataCore (`QuantumDriveGlobalParams`, the
`game-quantum` dataset): `minimumAltitudeForQuantum` (the build's minimum altitude) and
`maximumAtmosphericPressureForQuantum` (the pressure limit from the game data). A drive may
engage only above the first and where the air is thinner than the second.

## Where the number comes from

Nothing is stored in the repo. The app's own `game-bodies` dataset
(`crates/starorg-gamedata/src/domains/bodies.rs`), extracted from the user's own `Data.p4k` per
build (**Read game data**), already carries per planet and moon:

- `quantumMinimumAltitude`: `minimumAltitudeForQuantum`, repeated at the top of the file;
- `atmosphere.model.quantumPressureAltitude`: the height where the body's modelled pressure
  falls to the pressure limit, from the body's surface pressure, atmosphere height and the
  pressure law read out of the executable (0 when the surface pressure is under the limit).

The floor of a body is `max(quantumMinimumAltitude, quantumPressureAltitude)`.
`starorg_telemetry::qtfloor::QtFloors` reads it from the dataset; a new build's extraction
brings new floors on its own. The Mining tab (`query/bodies.rs` `place_body`) takes the same
higher of the two, but gives no figure at all when the build lacks the minimum and keeps gas
giants; here a body with only an air figure still gets that as its floor, and gas giants get
none (below).

Made-up example: a minimum of 2.0 km and a body whose air thins out to the limit at 6.1 km has
a 6.1 km floor; a moon whose air thins out at 300 m, or an airless one, has the 2.0 km minimum.

## Which body

Only cached data is read (`Tools::cached_bodies`): the cockpit never starts an extraction. The
backend hands the floors to the stream host when a stream starts, when a replay starts (the
channel the screen streamed last, else the recording's own channel) and after **Read game
data** (`TelemetryHost::set_qt_floors`). Each live or replayed frame then gets `qt_floor` from
the frame's place, `actor.state.location.hierarchy` (outer to inner: system, star, planet or
moon, station or zone): first the innermost entry whose `id` is a body's star map record
(`Example1b` = `StarMapObject.Example1b`, case ignored) anywhere in the place; only when no id
matches, the innermost entry whose display name is a body's name (case and spaces folded). A
moon wins over its planet; a station or zone is passed over.

A gas giant (`gasGiant` in the dataset) gets no floor: the air model is not meaningful for a body
without a surface, and its figure would read as a climb of tens of km at its orbital stations.
When the innermost body of the place is a gas giant (a station in its orbit names it), nothing
shows and `qt_available` stays silent; its moons keep their own floors.

No floor (the line is hidden) when the frame names no body (deep space, a Lagrange point, a
belt), names one the data does not know, or the dataset is not read yet. The location block is
absent on builds before it was added (`place` is then `None`); how often frames of a current
build lack it has not been measured. So the stream host keeps the last matched body for 4 s
(`qtfloor::QtHold`, `HOLD_MS`) over frames that name none, and drops it at once on another
vehicle, on leaving the vehicle, during quantum travel, when the altitude goes away, on a gas
giant and when a replay seeks backwards. The held floor goes to both the frame and the alert
engine. A body named only by a translated display name and an unknown id would not match.

When the host has no floors at all for the build (`game-bodies` not read), every frame carries
`qt_no_data: true` (the LAN projection passes it on). The cockpit then shows no line but adds
one sentence to the Altitude cell's tooltip and screen-reader text, pointing to **Read game
data**, only in a ship with an altitude (near a body) and a seat with the pilot's instruments.

## Which altitude

The floor is compared with the cockpit's altitude: the frame's `altitude`, else
`radar_altitude` (above the ground). The model counts from the body's terrain radius; the game
subtracts a further per-body offset (inferred to be the ocean level) that is not applied, and
`radar_altitude` is above the terrain, not the datum. Either way the comparison is an estimate,
and every text says **est.**

## The alert

`qt_available` (info) chimes when, in NAV with a quantum drive seen on the vehicle
(`$quantum_seen`), `$qt_floor_margin` (altitude minus floor) reaches 0. A floor after none, or
another body's floor, is a new baseline (`AlertEngine::set_qt_floor` takes the body's key), so
arriving above a floor or flying level onto a body with a lower one does not chime. It re-arms
250 m or 15 % of the floor below it, whichever is deeper, with a 300 s cooldown (app settings,
not game values).

## Where it shows

The cockpit (`Cockpit.svelte`, `QuantumStrip.svelte`, logic in `app/src/lib/cockpit/qtFloor.ts`),
so the Live telemetry page, the telemetry display window and a paired device's LAN view page
(which renders the same cockpit; the LAN projection passes `qt_floor`). Not on the stream
overlay, the glance bar or the bridge. With made-up numbers:

- SCM: a grey "QT min 3.2 km est." under the altitude.
- NAV (or the quantum operator mode): below the floor an amber "↑ 1.4 km to QT est." and, when
  the frame has a quantum drive, the quantum card's "Too low: climb 1.4 km" with a climb bar;
  spooling there reads "Blocked by atmosphere (est.)" where the body's air figure is above the
  minimum, else "Too low for quantum (est.)"; above the floor a green "QT clear est.".
- Hidden on foot, in a non-spaceship vehicle, in a seat without the pilot's instruments, and
  while a jump aligns or travels.

## Limits

- Never checked in flight. The pressure law, the inferred struct mappings and the assumption
  that the quantum gate compares against this same pressure are all unverified.
- One temperature and no weather: the real pressure varies with place, time of day and
  weather, which can move the cutoff by a few km on some bodies.
- The altitude datum differs (above).
- A frame's `atmospheric_density` is not used; one in-flight reading at the cutoff would check
  the model.
