---
title: Quantum floor (lowest altitude for quantum travel)
tags: [docs]
updated: 2026-12-22
---

# Quantum floor (lowest altitude for quantum travel)

How the Live cockpit's "QT min" line is worked out, where it shows, and what it does not know.
User-facing wording: [user guide, Live telemetry](user-guide.md#live-telemetry). Alert:
`qt_available` in [telemetry-alerts](telemetry-alerts.md).

## What the game says

Two global quantum rules live in the build's DataCore (`QuantumDriveGlobalParams`, the
`game-quantum` dataset): `minimumAltitudeForQuantum` (2,000 m on LIVE 5.0.205) and
`maximumAtmosphericPressureForQuantum` (0.4 atm). A drive may engage only above the first and
where the air is thinner than the second.

## Where the number comes from

Nothing is stored in the repo. The app's own `game-bodies` dataset
(`crates/starorg-gamedata/src/domains/bodies.rs`), extracted from the user's own `Data.p4k` per
build (**Read game data**), already carries per planet and moon:

- `quantumMinimumAltitude`: `minimumAltitudeForQuantum`, repeated at the top of the file;
- `atmosphere.model.quantumPressureAltitude`: where the body's modelled pressure falls to the
  0.4 atm ceiling, `scaleHeight × ln(pressure / 0.4)` with
  `scaleHeight = height / ln(pressure / 0.0001)` (the law read out of the executable; 0 when
  the surface pressure is under the ceiling).

The floor of a body is `max(quantumMinimumAltitude, quantumPressureAltitude)`, the same rule
the Mining tab uses (`query/bodies.rs` `place_body`). `starorg_telemetry::qtfloor::QtFloors`
reads it from the dataset; a new build's extraction brings new floors on its own.

LIVE 5.0.205 holds 30 bodies with a star map record (Stanton 17 including `ellis3`, Pyro 12, Nyx 1).
Examples from that build's data (gas giants left out, below): Hurston 7.1 km (air), microTech 3.5 km (air), Daymar 2.0 km
(the minimum; its air thins out at 233 m), Yela 2.0 km (no air).

## Which body

Only cached data is read (`Tools::cached_bodies`): the cockpit never starts an extraction. The
backend hands the floors to the stream host when a stream starts and after **Read game data**
(`TelemetryHost::set_qt_floors`). Each live or replayed frame then gets `qt_floor` from the
frame's place, `actor.state.location.hierarchy` (outer to inner: system, star, planet or moon,
station or zone): the innermost entry that is a body, by its `id` against the star map record
(`Stanton2b` = `StarMapObject.Stanton2b`), else by its display name against the body's name
(case and spaces folded). A moon wins over its planet; a station or zone is passed over.

Gas giants (`gasGiant` in the dataset: Crusader, Pyro V) get no floor: nobody lands there, and
their modelled air puts it 100 km and more up (117 km at Crusader on LIVE 5.0.205), a "climb"
that would only be noise at their orbital stations. When the innermost body of the place is a
gas giant (a station in its orbit names it), nothing shows and `qt_available` stays silent; its
moons keep their own floors.

No floor (the line is hidden) when the frame has no location block (older builds; a minority
of frames carry it), names no body (deep space, a Lagrange point, a belt), names one the data
does not know, or the dataset is not read yet. A body named only by a translated display name
and an unknown id would not match.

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

## Where it shows

The cockpit (`Cockpit.svelte`, `QuantumStrip.svelte`, logic in `app/src/lib/cockpit/qtFloor.ts`),
so the Live telemetry page, the telemetry display window and a paired device's LAN view page
(which renders the same cockpit; the LAN projection passes `qt_floor`). Not on the stream
overlay, the glance bar or the bridge.

- SCM: a grey "QT min 3.2 km est." under the altitude.
- NAV (or the quantum operator mode): below the floor an amber "↑ 1.4 km to QT est." and the
  quantum card's "Too low: climb 1.4 km" with a climb bar; spooling there reads "Blocked by
  atmosphere (est.)"; above the floor a green "QT clear est.".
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
