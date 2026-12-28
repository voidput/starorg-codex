#!/usr/bin/env python3
"""Bake StarOrg Lab's surface sites and their loot into crates/starorg-mcp/data/lab-sites.json (the `site` tool).

    python3 scripts/build_mcp_sites.py --lab <starorg-lab checkout> [--ref origin/main]

Reads the committed files of `--ref` with `git show`, so the checkout's branch and uncommitted work do not matter:
public/map-sites.json (sites, regions, clusters, tile kinds), public/map-site-loot.json (loot slots, who holds a
site, contracts that can pick it; Nyx I only) and public/map.json (body names, systems, radii). Records the ref, its
commit and each file's build, so the tool can say how old the data is.

Kept as the map keeps it (src/map/sites.ts `withSites`, src/map/loot.ts `parseLoot`): sites on bodies the map lists as
a planet or moon, with a valid id, name, category and position; tiles only when the whole list is valid; loot slots whose
config has a name and a count over 0; a holder with a name; contracts that exist. Tile positions are not kept: the tool
counts tiles, it draws no plan. Decoding (lat / long, odds, groups) is the tool's (crates/starorg-mcp/src/sites.rs).

Stops with a message that names the body and the row on what the crate's types cannot read: a slot count that is
not a whole number, a contract row that is not 4 texts, a loot config without a text `n` (or other fields of the
wrong type), a duplicate site id on one body, a body without a radius. Tests: scripts/tests/build_mcp_sites_test.py.
"""

import argparse
import json
import math
import re
import subprocess
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/starorg-mcp/data/lab-sites.json"
SITE_ID = re.compile(r"^s:[A-Za-z0-9_]+:[0-9a-f]{6,32}$")


def num(v) -> bool:
    return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)


def vec(v) -> bool:
    return isinstance(v, list) and len(v) == 3 and all(num(x) for x in v)


def text(v) -> str:
    return v if isinstance(v, str) else ""


def count(v, where: str) -> int:
    """a whole number (3 or 3.0), else stop: the crate reads counts and indexes as integers"""
    if num(v) and float(v).is_integer():
        return int(v)
    raise SystemExit(f"{where}: slot count {v!r} is not a whole number")


def config(c, where: str) -> dict:
    """a loot config the crate's `Config` reads: `n` text; `r`, `w` text; `p` a number; `it`, `k` lists"""
    ok = isinstance(c, dict) and isinstance(c.get("n"), str) \
        and all(c.get(k) is None or isinstance(c[k], str) for k in ("r", "w")) \
        and (c.get("p") is None or num(c["p"])) \
        and (c.get("it") is None or isinstance(c["it"], list)) \
        and (c.get("k") is None or (isinstance(c["k"], list) and all(isinstance(x, str) for x in c["k"])))
    if not ok:
        raise SystemExit(f"{where}: config {json.dumps(c)[:200]} is not what the crate reads (n text, r/w text, p number, it list, k list of text)")
    return c


def bake(stars: dict, sites: dict, loot: dict) -> tuple[list[dict], dict]:
    """the bodies of the baked file and what was kept; stops on a shape the crate would refuse"""
    by_id = {l["id"]: l for l in stars["locations"]}
    bodies, counts = [], {"sites": 0, "with loot": 0}
    for bid, v in sites["bodies"].items():
        body = by_id.get(bid)
        if not body or body.get("k") not in ("planet", "moon") or not isinstance(v, dict):
            continue
        radius = (body.get("body") or {}).get("radius", body.get("r"))
        if not num(radius):
            raise SystemExit(f"{bid}: no radius in map.json (body.radius or r)")
        regions = [[r["n"], text(r.get("b"))] for r in v.get("regions", []) if isinstance(r.get("n"), str) and vec(r.get("loc"))]
        # clusters are referred to by index: keep the slots, blank the bad ones
        clusters = [[text(c.get("n")), c["r"] if isinstance(c.get("r"), int) and 0 <= c["r"] < len(regions) else None]
                    if isinstance(c, dict) and vec(c.get("loc")) else ["", None] for c in v.get("clusters", [])]
        tiles = [t[:2] for t in v.get("tiles", []) if isinstance(t, list) and isinstance(t[0], str) and num(t[1])]
        lb = loot["bodies"].get(bid) if isinstance(loot.get("bodies"), dict) else None
        if lb:
            configs = [config(c, f"{bid} config {i}") for i, c in enumerate(lb.get("configs", []))]
            contracts = []
            for i, c in enumerate(lb.get("contracts", [])):
                if not (isinstance(c, list) and len(c) == 4 and all(isinstance(x, str) for x in c)):
                    raise SystemExit(f"{bid} contract {i}: {json.dumps(c)[:200]} is not 4 texts (id, title, giver, scope)")
                contracts.append(c)
        out_sites, seen = [], set()
        for s in v.get("sites", []):
            if not isinstance(s, dict) or not all(isinstance(s.get(k), str) for k in ("id", "n", "c")) or not vec(s.get("loc")):
                continue
            if not SITE_ID.match(f"s:{bid}:{s['id']}") or f"s:{bid}:{s['id']}" in by_id:
                continue
            if s["id"] in seen:
                raise SystemExit(f"{bid}: duplicate site id {s['id']} ({s['n']}): the tool finds sites and their loot by id")
            seen.add(s["id"])
            o = {"id": s["id"], "n": s["n"], "c": s["c"], "loc": s["loc"]}
            if isinstance(s.get("cl"), int) and 0 <= s["cl"] < len(clusters):
                o["cl"] = s["cl"]
            for k in ("hub", "az", "g"):
                if s.get(k):
                    o[k] = 1
            for k in ("gh", "pad"):
                if num(s.get(k)) and s[k] > 0:
                    o[k] = s[k]
            for k in ("sz", "fac"):
                if isinstance(s.get(k), str):
                    o[k] = s[k]
            t = s.get("t")
            if isinstance(t, list) and t and len(t) % 4 == 0 and all(num(x) for x in t) \
                    and all(isinstance(t[i], int) and 0 <= t[i] < len(tiles) for i in range(0, len(t), 4)):
                n: dict[int, int] = {}
                for i in range(0, len(t), 4):
                    n[t[i]] = n.get(t[i], 0) + 1
                o["t"] = [[k, c] for k, c in sorted(n.items())]
            if lb and isinstance(e := lb["sites"].get(s["id"]), dict):
                l = e.get("l") if isinstance(e.get("l"), list) else []
                pairs = [(l[i], count(l[i + 1], f"{bid} site {s['id']}")) for i in range(0, len(l) - 1, 2)]
                o["l"] = [x for c, k in pairs
                          if isinstance(c, int) and 0 <= c < len(configs) and configs[c]["n"] and k > 0
                          for x in (c, k)]
                if isinstance(e.get("f"), int) and 0 <= e["f"] < len(lb["factions"]) and lb["factions"][e["f"]].get("n"):
                    o["f"] = e["f"]
                if isinstance(e.get("m"), int) and 0 <= e["m"] < len(lb["lists"]):
                    o["m"] = e["m"]
                counts["with loot"] += 1
            out_sites.append(o)
        counts["sites"] += len(out_sites)
        b = {"id": bid, "name": body["n"], "system": body["s"], "radius": radius,
             "regions": regions, "clusters": clusters, "tiles": tiles, "sites": out_sites}
        if lb:
            b["loot"] = {
                "factions": [{"n": text(f.get("n")), **({"h": f["h"]} if isinstance(f.get("h"), str) and f["h"] else {})} for f in lb.get("factions", [])],
                "configs": configs,
                "contracts": contracts,
                "lists": [[i for i in l if isinstance(i, int) and 0 <= i < len(contracts) and contracts[i][0]] for l in lb.get("lists", [])],
            }
        bodies.append(b)
    return bodies, counts


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--lab", required=True, type=Path)
    ap.add_argument("--ref", default="origin/main")
    a = ap.parse_args()

    def git(*args: str) -> str:
        return subprocess.run(["git", "-C", a.lab, *args], capture_output=True, text=True, check=True, encoding="utf-8").stdout

    def lab(path: str):
        return json.loads(git("show", f"{a.ref}:{path}"))

    commit = git("rev-parse", a.ref).strip()
    date = git("show", "-s", "--format=%cs", a.ref).strip()
    stars, sites, loot = lab("public/map.json"), lab("public/map-sites.json"), lab("public/map-site-loot.json")
    bodies, counts = bake(stars, sites, loot)

    head = {"lab": {"ref": a.ref, "commit": commit, "date": date}, "channel": sites.get("channel", ""),
            "sitesBuild": sites.get("build", ""), "sitesExtracted": sites.get("extracted", ""),
            "lootBuild": loot.get("build", ""), "lootChannel": loot.get("channel", ""), "mapBuild": stars.get("build", "")}
    # One line per site: diffs stay readable.
    parts = [json.dumps(head, ensure_ascii=False, separators=(",", ":"))[:-1] + ',\n"bodies":[']
    for i, b in enumerate(bodies):
        rows = ",\n".join(json.dumps(s, ensure_ascii=False, separators=(",", ":")) for s in b.pop("sites"))
        lb = b.pop("loot", None)
        parts.append(("," if i else "") + "\n" + json.dumps(b, ensure_ascii=False, separators=(",", ":"))[:-1]
                     + (',\n"loot":' + json.dumps(lb, ensure_ascii=False, separators=(",", ":")) if lb else "")
                     + ',\n"sites":[\n' + rows + "\n]}")
    OUT.write_text("".join(parts) + "\n]}\n", encoding="utf-8")
    print(f"{len(bodies)} bodies, {counts['sites']} sites ({counts['with loot']} with loot); "
          f"{OUT.name}: {OUT.stat().st_size // 1024} KB from {a.ref} {commit[:10]}")


if __name__ == "__main__":
    main()
