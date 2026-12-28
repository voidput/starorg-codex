#!/usr/bin/env python3
"""Tests for scripts/build_mcp_sites.py: a synthetic Lab (names and numbers invented) is baked, and
shapes the MCP crate's types would refuse stop the bake with a message that names them.
Run: python3 scripts/tests/build_mcp_sites_test.py
"""
from __future__ import annotations

import copy
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import build_mcp_sites as b  # noqa: E402

STARS = {"build": "1.0", "locations": [{"id": "Zz1", "n": "Zeta I", "k": "planet", "s": "Zeta", "r": 1000, "body": {"radius": 1000}}]}
SITES = {"build": "1.0", "channel": "live", "bodies": {"Zz1": {
    "regions": [{"n": "Zz Region", "b": "grass", "loc": [0, 0, 1]}],
    "clusters": [{"n": "Zz Cluster", "r": 0, "loc": [0, 0, 1]}],
    "tiles": [["compound", 100], ["cover", 5]],
    "sites": [
        {"id": "aaaaaa01", "n": "Zz Fort", "c": "compound", "cl": 0, "loc": [0, 0, 1001], "t": [0, 1, 2, 3, 1, 4, 5, 6, 1, 7, 8, 9]},
        {"id": "aaaaaa02", "n": "Zz Cave", "c": "cave", "loc": [1001, 0, 0]},
    ]}}}
LOOT = {"build": "1.1", "channel": "live", "bodies": {"Zz1": {
    "factions": [{"n": "Zz Legion", "h": "Hostile"}],
    "configs": [{"n": "Zz Box Common", "r": "Common", "k": ["Food"]}],
    "contracts": [["c1", "Zz Job", "Zz Corp", "Sector"]],
    "lists": [[0]],
    "sites": {"aaaaaa01": {"l": [0, 3], "f": 0, "m": 0}}}}}


def bake(stars=STARS, sites=SITES, loot=LOOT):
    return b.bake(copy.deepcopy(stars), copy.deepcopy(sites), copy.deepcopy(loot))


class Bake(unittest.TestCase):
    def test_a_synthetic_lab_bakes(self):
        bodies, counts = bake()
        (zz,) = bodies
        self.assertEqual((zz["name"], zz["system"], zz["radius"]), ("Zeta I", "Zeta", 1000))
        fort = zz["sites"][0]
        self.assertEqual(fort["t"], [[0, 1], [1, 2]])
        self.assertEqual((fort["l"], fort["f"], fort["m"]), ([0, 3], 0, 0))
        self.assertEqual(counts["sites"], 2)

    def test_whole_float_slot_counts_are_read_as_counts(self):
        loot = copy.deepcopy(LOOT)
        loot["bodies"]["Zz1"]["sites"]["aaaaaa01"]["l"] = [0, 3.0]
        self.assertEqual(bake(loot=loot)[0][0]["sites"][0]["l"], [0, 3])

    def test_refused_shapes_name_what_is_wrong(self):
        cases = []
        x = copy.deepcopy(LOOT)
        x["bodies"]["Zz1"]["sites"]["aaaaaa01"]["l"] = [0, 2.5]
        cases.append(("slot count", {"loot": x}))
        x = copy.deepcopy(LOOT)
        x["bodies"]["Zz1"]["contracts"] = [["c1", "Zz Job", "Zz Corp"]]
        cases.append(("contract", {"loot": x}))
        x = copy.deepcopy(LOOT)
        del x["bodies"]["Zz1"]["configs"][0]["n"]
        cases.append(("config", {"loot": x}))
        x = copy.deepcopy(LOOT)
        x["bodies"]["Zz1"]["configs"][0]["k"] = "Food"
        cases.append(("config", {"loot": x}))
        x = copy.deepcopy(SITES)
        x["bodies"]["Zz1"]["sites"].append(dict(x["bodies"]["Zz1"]["sites"][0], n="Zz Twin"))
        cases.append(("duplicate site id", {"sites": x}))
        x = copy.deepcopy(STARS)
        del x["locations"][0]["body"], x["locations"][0]["r"]
        cases.append(("radius", {"stars": x}))
        for word, kw in cases:
            with self.subTest(word), self.assertRaises(SystemExit) as e:
                bake(**kw)
            self.assertIn(word, str(e.exception))
            self.assertIn("Zz1", str(e.exception))


if __name__ == "__main__":
    unittest.main()
