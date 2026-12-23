#!/usr/bin/env python3
"""Tests for scripts/voice_packs.py: the table parsers, the id checks of `build`, the trim bounds
and the ebur128 summary parser; with ffmpeg on PATH, one `build` of a generated half-second tone
into a temporary voice folder. Run: python3 scripts/tests/voice_packs_test.py
"""
from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import voice_packs as vp  # noqa: E402


class Tables(unittest.TestCase):
    def test_lines_md_rows(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "LINES.md"
            p.write_text('# x\n\n| Rule id | Line |\n|---|---|\n| `hull_critical` | "Hull critical!" |\n| `g_load` | Heavy G\'s |\n', encoding="utf-8")
            self.assertEqual(vp.read_lines(p), {"hull_critical": "Hull critical!", "g_load": "Heavy G's"})

    def test_tsv_rows_comments_and_quotes(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "lines.tsv"
            p.write_text('# rule\tline\n\nmissile_lock\t"Lock warning"\r\nqt_arrived\tArrived.\nnot a row\n', encoding="utf-8")
            self.assertEqual(vp.read_tsv(p), {"missile_lock": "Lock warning", "qt_arrived": "Arrived."})

    def test_lines_md_wins_over_tsv(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "LINES.md").write_text('| `g_load` | "md" |\n', encoding="utf-8")
            (Path(d) / "lines.tsv").write_text("g_load\ttsv\n", encoding="utf-8")
            self.assertEqual(vp.read_source_lines(Path(d)), {"g_load": "md"})


class Ids(unittest.TestCase):
    speaking = {"missile_lock", "missile_locked", "missile_incoming", "hull_critical"}

    def test_plan(self):
        plan = vp.plan_clips(
            ["missile_lock.mp3", "hull_critical.WAV", "hit.mp3", "notes.txt", "LINES.md", "missile_locked.ogg", "missile_locked.flac"],
            self.speaking,
            {"missile_lock": "Lock", "missile_incoming": "Inbound"},
        )
        self.assertEqual(plan["clips"], {"hull_critical": "hull_critical.WAV", "missile_lock": "missile_lock.mp3", "missile_locked": "missile_locked.flac"})
        self.assertEqual(plan["no_rule"], ["hit.mp3"])
        self.assertEqual(plan["duplicate"], ["missile_locked"])
        self.assertEqual(plan["no_clip"], ["missile_incoming"])
        self.assertEqual(plan["no_line"], ["hull_critical", "missile_locked"])
        self.assertEqual(plan["line_no_clip"], ["missile_incoming"])

    def test_speaking_rules_are_real_and_hold_the_missile_stages(self):
        ids = vp.speaking_rule_ids()
        self.assertTrue({"missile_lock", "missile_locked", "missile_incoming"} <= ids)
        self.assertTrue(ids <= vp.rule_ids())
        self.assertNotIn("corpse", ids)  # a rule with no callout takes no line


class Force(unittest.TestCase):
    def test_build_refuses_recordings_inside_the_pack_it_replaces(self):
        with tempfile.TemporaryDirectory() as d:
            voice = Path(d) / "voice"
            pack = voice / "mine"
            (pack / "raw").mkdir(parents=True)
            (pack / "raw" / "qt_arrived.wav").write_bytes(b"")
            (pack / "keep.txt").write_text("x")
            old = vp.VOICE, vp.INDEX
            vp.VOICE, vp.INDEX = voice, voice / "index.json"
            try:
                for src in (pack, pack / "raw", Path(d) / "voice" / "." / "mine" / "raw"):
                    with self.assertRaises(SystemExit) as e:
                        vp.cmd_build(argparse.Namespace(src=src, id="mine", name="M", category="funny", author="t", voice=None, explicit=False, force=True))
                    self.assertIn("inside", str(e.exception))
            finally:
                vp.VOICE, vp.INDEX = old
            self.assertTrue((pack / "keep.txt").exists() and (pack / "raw" / "qt_arrived.wav").exists(), "nothing deleted")
        self.assertTrue(vp.inside(Path("/a/b/c"), Path("/a/b")) and vp.inside(Path("/a/b"), Path("/a/b")))
        self.assertFalse(vp.inside(Path("/a/bc"), Path("/a/b")) or vp.inside(Path("/a"), Path("/a/b")))


class Audio(unittest.TestCase):
    def test_bounds_pad_and_clamp(self):
        rate = 1000
        s = [0.0] * 500 + [0.5] * 1000 + [0.0] * 500
        start, end = vp.speech_bounds(s, rate)
        self.assertAlmostEqual(start, 0.5 - vp.TRIM_BEFORE_S)
        self.assertAlmostEqual(end, 1.5 + vp.TRIM_AFTER_S)
        self.assertEqual(vp.speech_bounds([0.9] * 100, rate), (0.0, 0.1))
        self.assertEqual(vp.speech_bounds([0.0] * 10, rate), (0.0, 0.01))

    def test_ebur128_summary(self):
        err = """[Parsed_ebur128_0 @ 0x1] Summary:

  Integrated loudness:
    I:         -14.2 LUFS
    Threshold: -24.3 LUFS

  True peak:
    Peak:       -1.1 dBFS
"""
        self.assertEqual(vp.parse_ebur128(err), (-14.2, -1.1))
        self.assertEqual(vp.parse_ebur128("nothing"), (None, None))


@unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "ffmpeg not on PATH")
class Build(unittest.TestCase):
    def test_a_tone_becomes_a_pack_at_the_target(self):
        with tempfile.TemporaryDirectory() as d:
            src, voice = Path(d) / "raw", Path(d) / "voice"
            src.mkdir()
            voice.mkdir()
            # 0.3 s of silence, 0.5 s of a quiet 440 Hz tone, 0.3 s of silence.
            subprocess.run(
                ["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=0.5:sample_rate=48000",
                 "-af", "volume=0.05,adelay=300,apad=pad_dur=0.3", str(src / "qt_arrived.wav")],
                check=True,
            )
            (src / "lines.tsv").write_text("qt_arrived\tArrived.\n", encoding="utf-8")
            old = vp.VOICE, vp.INDEX
            vp.VOICE, vp.INDEX = voice, voice / "index.json"
            try:
                vp.cmd_build(argparse.Namespace(src=src, id="tone", name="Tone", category="funny", author="test", voice=None, explicit=False, force=False))
            finally:
                vp.VOICE, vp.INDEX = old
            out = voice / "tone" / "qt_arrived.ogg"
            lufs, tp = vp.measure(out)
            self.assertLessEqual(abs(lufs - vp.LOUDNESS_LUFS), vp.LOUDNESS_TOLERANCE)
            self.assertLessEqual(tp, vp.TRUE_PEAK_DBFS)
            self.assertLess(vp.duration(out), 0.8)  # the silence is trimmed
            idx = json.loads((voice / "index.json").read_text(encoding="utf-8"))
            self.assertEqual(idx["packs"][0]["lines"], {"qt_arrived": "Arrived."})
            self.assertEqual(json.loads((voice / "tone" / "pack.json").read_text())["category"], "funny")


if __name__ == "__main__":
    unittest.main(verbosity=2)
