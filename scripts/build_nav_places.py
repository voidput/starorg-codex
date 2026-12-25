#!/usr/bin/env python3
"""Bake StarOrg Lab's places on turning bodies into crates/starorg-nav/data/places.json.

    python3 scripts/build_nav_places.py --lab <starorg-lab checkout> [--ref origin/main]

Reads the committed files of `--ref` with `git show`, so the checkout's branch and uncommitted work
do not matter: public/map.json (places the star map lists), public/map-sites.json (surface sites it
does not), public/snares/universe.json (turning zones) and src/snares/lib/turnOffsets.json. Also
writes data/turn-offsets.json and tests/fixtures/readings.json (in-game readings the Lab publishes).

Left out: "Unoccupied territory" sites (nothing there), sites outside the turning zone, and bodies
with no turning zone or no turn offset (their places cannot be found from a reading).
"""

import argparse
import json
import math
import subprocess
from datetime import datetime
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent / "crates/starorg-nav"
# The star map's kinds, as the site categories name theirs.
MAP_KINDS = {"lz": "city", "comm": "comm", "station": "station", "asteroid": "station", "poi": "poi"}


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--lab", required=True, type=Path)
    ap.add_argument("--ref", default="origin/main")
    a = ap.parse_args()

    def lab(path: str):
        r = subprocess.run(["git", "-C", a.lab, "show", f"{a.ref}:{path}"], capture_output=True, text=True, check=True)
        return json.loads(r.stdout)

    stars, sites = lab("public/map.json"), lab("public/map-sites.json")
    offsets, universe = lab("src/snares/lib/turnOffsets.json"), lab("public/snares/universe.json")
    bodies, known = [], {}
    for system in universe["systems"]:
        for b in system["bodies"]:
            if b.get("spin") and b.get("grid") and b.get("radius") and b["id"] in offsets:
                known[b["id"]] = len(bodies)
                bodies.append({"id": b["id"], "name": b["name"], "system": system["name"], "pos": b["pos"],
                               "radius": b["radius"], "spin_hours": b["spin"], "grid": b["grid"]})

    places, named, left_out = [], [], {}
    for p in stars["locations"]:
        if p.get("tw") in known and p.get("loc"):
            places.append([known[p["tw"]], MAP_KINDS.get(p["k"], p["k"]), p["n"], p["loc"], ""])
    for body, v in sites["bodies"].items():
        regions, clusters = v.get("regions", []), v.get("clusters", [])
        if body in known:
            named += [[known[body], r["n"], r["b"], r["loc"]] for r in regions]
        for s in v["sites"]:
            if body not in known or s["c"] == "empty":
                why = "unoccupied" if s["c"] == "empty" else f"no turn for {body}"
                left_out[why] = left_out.get(why, 0) + 1
                continue
            cluster = clusters[s["cl"]] if "cl" in s else {}
            region = regions[cluster["r"]]["n"] if cluster.get("r") is not None else ""
            near = ", ".join(x for x in (cluster.get("n") or "", region) if x and x != s["n"])
            # A guild hall is a flag on the settlement it stands in.
            places.append([known[body], "guildhall" if s.get("gh") else s["c"], s["n"], s["loc"], near])
    # The game turns only what is inside the zone. A place in the planet's file but outside it (some
    # ship graveyards in space) has no known position.
    inside = [p for p in places if math.hypot(*p[3]) < bodies[p[0]]["grid"]]
    left_out["outside the turning zone"] = len(places) - len(inside)
    places = inside
    places.sort(key=lambda p: (p[0], p[2], p[1], p[3]))

    out = {"map_build": stars["build"], "sites_build": sites["build"], "bodies": bodies, "regions": named, "places": places}
    lines = json.dumps(out["bodies"], ensure_ascii=False, separators=(",", ":")).replace("},{", "},\n{")
    rows, areas = (",\n".join(json.dumps(p, ensure_ascii=False, separators=(",", ":")) for p in x)
                   for x in (places, named))
    (CRATE / "data/places.json").write_text(
        f'{{"map_build":"{stars["build"]}","sites_build":"{sites["build"]}",\n"bodies":{lines},\n"regions":[\n{areas}\n],\n"places":[\n{rows}\n]}}\n')
    (CRATE / "data/turn-offsets.json").write_text(json.dumps(offsets, indent=1) + "\n")

    # Readings inside a turning zone, with the place on that body they were taken at.
    by_id = {p["id"]: p for p in stars["locations"]}
    readings = []
    for r in lab("src/snares/lib/fieldSamples.json")["readings"]:
        t = by_id.get(r.get("targetId") or "", {})
        near = r.get("nearTurningBody") or {}
        if r["quality"] != "clean" or "T" not in r["time"] or t.get("tw") != near.get("bodyId") or not t.get("loc"):
            continue
        readings.append({"id": r["id"], "ms": round(datetime.fromisoformat(r["time"]).timestamp() * 1000), "role": r["role"], "pos": r["pos"],
                         "body": t["tw"], "place": t["n"], "distance": r.get("distanceToTargetCentre")})
    (CRATE / "tests/fixtures/readings.json").write_text(json.dumps(readings, indent=1, ensure_ascii=False) + "\n")
    print(len(bodies), "bodies,", len(places), "places,", len(readings), "readings; left out:", left_out)


if __name__ == "__main__":
    main()
