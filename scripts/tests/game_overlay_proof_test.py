#!/usr/bin/env python3
"""Tests for scripts/game-overlay-proof.py: that a picture without the overlay is told from one with
it. No window, no KWin. Needs Pillow. Run: python3 scripts/tests/game_overlay_proof_test.py
"""
import importlib.util
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
try:
    from PIL import Image, ImageDraw
except ImportError:
    Image = None

FILE = Path(__file__).resolve().parent.parent / "game-overlay-proof.py"
spec = importlib.util.spec_from_file_location("game_overlay_proof", FILE)
proof = importlib.util.module_from_spec(spec)
spec.loader.exec_module(proof)

PARTS = proof.proof_design()["pages"][0]["parts"]


@unittest.skipIf(Image is None, "needs Pillow")
class Pictures(unittest.TestCase):
    def setUp(self):
        self.boxes = proof.places(PARTS, (1920, 1080), (24, 24))
        self.picture = Image.new("RGBA", (1872, 1032))

    def draw(self, alpha, but=()):
        d = ImageDraw.Draw(self.picture)
        for name, box in self.boxes.items():
            if name not in but:
                d.rectangle(box, fill=(10, 20, 30, alpha))

    def test_a_blank_picture_shows_no_part(self):
        self.assertEqual(proof.not_drawn(self.picture, self.boxes), list(self.boxes))
        self.assertGreaterEqual(len(self.boxes), 6)

    def test_a_drawn_one_shows_all_and_one_missing_is_named(self):
        self.draw(230, but=["guns"])
        self.assertEqual(proof.not_drawn(self.picture, self.boxes), ["guns"])

    def test_a_fade_that_never_went_on_is_not_drawn(self):
        self.draw(12)
        self.assertEqual(proof.not_drawn(self.picture, self.boxes), list(self.boxes))

    def test_no_picture_at_all_is_not_drawn(self):
        self.assertEqual(proof.not_drawn(Image.new("RGBA", (1, 1)), self.boxes), list(self.boxes))


class Places(unittest.TestCase):
    def test_the_design_stays_together_in_the_middle(self):
        self.assertEqual(proof.places(PARTS, (1920, 1080), (24, 24))["party"], (8, 8, 488, 408))
        # The owner's screen, 4096 x 1728 at 1.25: 1.2796 as large, 410 px free at each side.
        wide = proof.places(PARTS, (3277, 1382), (0, 0), 1.25)["party"]
        self.assertEqual(wide, (564, 51, 1332, 691))
        self.assertNotIn("alerts", proof.places(PARTS, (1920, 1080), (0, 0)))


if __name__ == "__main__":
    unittest.main()
