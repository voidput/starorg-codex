#!/usr/bin/env python3
"""Voice packs for the live telemetry callouts (docs/plans/specs/alert-sounds.md, "Voice packs").

A pack is a folder under app/src/assets/voice/<id>/ with
  pack.json  {"name", "author", "kind": "voice", "category": male|female|funny|rude,
              "explicit": bool (optional, default false), "voice": "<voice name>" (optional)}
  LINES.md   a table: | `<rule id>` | "<spoken line>" |
  <rule id>.ogg  one recorded line per Codex alert rule id (crates/starorg-telemetry/data/
                 alerts.default.json); a pack may cover only some rules.

Commands (standard library; build and check also need ffmpeg and ffprobe on PATH):
  index [--check]   write app/src/assets/voice/index.json from the folders (the app and the
                    Rust side both read it); --check fails when it is out of date.
  import SRC ID --category C [--explicit] [--legacy]
                    copy a pack folder in. --legacy: SRC names its files by the older pack alert
                    ids (missile_lock, hit, ...); they are renamed to Codex rule ids by LEGACY_IDS
                    and lines without a true Codex rule are left out.
  build SRC ID --name N --category C --author A [--voice V] [--explicit] [--force]
                    turn raw recordings into a finished pack: SRC holds `<rule id>.mp3|wav|ogg|
                    flac` and the words in LINES.md (the table above) or lines.tsv (`rule<TAB>
                    line`). Ids are checked against the rules (a clip with no rule stops the
                    build; rules with a callout but no clip are listed), each clip is trimmed,
                    brought to the packs' loudness (LOUDNESS_LUFS, true peak at or below
                    TRUE_PEAK_DBFS) and encoded as the packs are (Ogg Vorbis q5, 48 kHz mono),
                    then pack.json and LINES.md are written and `index` runs.
  check ID [--max-seconds S]
                    per clip of one pack: duration, loudness and true peak; flags a clip
                    longer than S (default MAX_SECONDS), off the loudness target or over the
                    true-peak limit. Exit 1 on a loudness or peak flag.

Adding a pack: `build` (or drop a finished folder in, or `import`, then `index`), `check`,
commit the folder and index.json. docs/plans/specs/alert-sounds.md "Adding a voice pack".
"""
from __future__ import annotations

import argparse
import array
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VOICE = ROOT / "app" / "src" / "assets" / "voice"
INDEX = VOICE / "index.json"
RULES = ROOT / "crates" / "starorg-telemetry" / "data" / "alerts.default.json"

CATEGORIES = ("male", "female", "funny", "rude")
PACK_ID = re.compile(r"^[a-z0-9_]{1,32}$")
LINE_ROW = re.compile(r'^\|\s*`([a-z0-9_]+)`\s*\|\s*"?(.*?)"?\s*\|\s*$')

# Older pack alert id -> the Codex rule its spoken line is true for. Only where the line holds for
# the rule: missile_lock ("missile lock detected") is the missile's stage 2 (`missile_locked`), not
# stage 1; shields_down ("shields gone") is the emitters losing power, not shields at 25 %;
# fuel_low is hydrogen at 20 %, not the critical 10 % or quantum fuel. No Codex rule for pull_up,
# heart_rate_high or qt_ready: left out.
LEGACY_IDS = {
    "missile_lock": "missile_locked",
    "missile_incoming": "missile_incoming",
    "hull_critical": "hull_critical",
    "health_low": "health_low",
    "shields_down": "shield_emitters_lost",
    "hit": "hit_warning",
    "oxygen_low": "oxygen_low",
    "collision": "proximity_warning",
    "fuel_low": "hydrogen_low",
    "qt_arrived": "qt_arrived",
}


def rel(p: Path) -> str:
    """`p` relative to the repo when it is inside it (messages)."""
    try:
        return str(p.relative_to(ROOT))
    except ValueError:
        return str(p)


def rule_ids() -> set[str]:
    return {r["id"] for r in json.loads(RULES.read_text(encoding="utf-8"))["rules"]}


def read_lines(md: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    if not md.is_file():
        return out
    for row in md.read_text(encoding="utf-8").splitlines():
        m = LINE_ROW.match(row.strip())
        if m:
            out[m.group(1)] = m.group(2).strip()
    return out


def build_index() -> dict:
    rules = rule_ids()
    packs = []
    errors = []
    for d in sorted(p for p in VOICE.iterdir() if p.is_dir()):
        pid = d.name
        if not PACK_ID.match(pid) or pid == "system":
            errors.append(f"{pid}: a pack id is 1-32 of a-z, 0-9, _ (not 'system')")
            continue
        try:
            meta = json.loads((d / "pack.json").read_text(encoding="utf-8"))
        except (OSError, ValueError) as e:
            errors.append(f"{pid}: pack.json: {e}")
            continue
        if meta.get("kind", "voice") != "voice":
            errors.append(f"{pid}: kind must be voice")
        cat = meta.get("category")
        if cat not in CATEGORIES:
            errors.append(f"{pid}: category must be one of {', '.join(CATEGORIES)}")
        texts = read_lines(d / "LINES.md")
        lines = {}
        for f in sorted(d.glob("*.ogg")):
            rid = f.stem
            if rid not in rules:
                errors.append(f"{pid}/{f.name}: no Codex alert rule {rid}")
                continue
            lines[rid] = texts.get(rid, "")
        for f in d.iterdir():
            if f.is_file() and f.suffix != ".ogg" and f.name not in ("pack.json", "LINES.md"):
                errors.append(f"{pid}/{f.name}: only pack.json, LINES.md and <rule id>.ogg")
        if not lines:
            errors.append(f"{pid}: no lines")
        packs.append(
            {
                "id": pid,
                "name": str(meta.get("name") or pid),
                "author": str(meta.get("author") or ""),
                "voice": meta.get("voice"),
                "category": cat,
                "explicit": bool(meta.get("explicit", False)),
                "lines": lines,
            }
        )
    if errors:
        sys.exit("voice packs:\n  " + "\n  ".join(errors))
    return {
        "$comment": "Generated by scripts/voice_packs.py index from the pack folders here; do not edit. "
        "lines: Codex alert rule id -> spoken line (from LINES.md).",
        "packs": packs,
    }


def cmd_index(check: bool) -> None:
    text = json.dumps(build_index(), indent=2, ensure_ascii=False) + "\n"
    if check:
        if not INDEX.is_file() or INDEX.read_text(encoding="utf-8") != text:
            sys.exit(f"{rel(INDEX)} is out of date: run python3 scripts/voice_packs.py index")
        print("voice index up to date")
        return
    INDEX.write_text(text, encoding="utf-8")
    print(f"wrote {rel(INDEX)}")


def cmd_import(src: Path, pid: str, category: str, explicit: bool, legacy: bool) -> None:
    if not PACK_ID.match(pid) or pid == "system":
        sys.exit("bad pack id")
    if category not in CATEGORIES:
        sys.exit("bad category")
    meta = json.loads((src / "pack.json").read_text(encoding="utf-8"))
    texts = read_lines(src / "LINES.md")
    rules = rule_ids()
    dest = VOICE / pid
    if dest.exists():
        sys.exit(f"{dest} exists")
    dest.mkdir(parents=True)
    rows = []
    for f in sorted(src.glob("*.ogg")):
        rid = LEGACY_IDS.get(f.stem) if legacy else f.stem
        if rid is None or rid not in rules:
            print(f"skipped {f.name}: no Codex rule")
            continue
        shutil.copyfile(f, dest / f"{rid}.ogg")
        rows.append((rid, texts.get(f.stem, "")))
    voice = meta.get("voice")
    m = re.search(r"'([^']+)'", str(meta.get("author", "")))
    if not voice and m:
        voice = m.group(1)
    out = {
        "name": meta.get("name") or pid,
        "author": str(meta.get("author") or "").replace(", generated for this repo", ", generated by the StarOrg Codex owner"),
        "kind": "voice",
        "category": category,
        "explicit": explicit or bool(meta.get("explicit", False)),
    }
    if voice:
        out["voice"] = voice
    (dest / "pack.json").write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    md = [
        f"# {out['name']} voice pack: spoken lines",
        "",
        "One Ogg Vorbis file per Codex alert rule id, `<rule id>.ogg`. Voice lines generated with",
        f"the ElevenLabs voice \"{voice or out['name']}\". Rules without a line here use the",
        "fallback in docs/plans/specs/alert-sounds.md (this computer's voice).",
        "",
        "| Rule id | Line |",
        "|---|---|",
    ]
    md += [f'| `{rid}` | "{t}" |' for rid, t in sorted(rows)]
    (dest / "LINES.md").write_text("\n".join(md) + "\n", encoding="utf-8")
    print(f"imported {len(rows)} lines into {rel(dest)}; run: python3 scripts/voice_packs.py index")


# ---- build and check: raw recordings to a finished pack (needs ffmpeg) -------------------------

# The bundled packs' one loudness (docs/plans/specs/alert-sounds.md "Loudness").
LOUDNESS_LUFS = -14.0
LOUDNESS_TOLERANCE = 0.5
TRUE_PEAK_DBFS = -1.0
# Length guideline for a line; `check` flags longer clips (missile inbound may run longer).
MAX_SECONDS = 5.0
SAMPLE_RATE = 48000
TRIM_BEFORE_S, TRIM_AFTER_S = 0.040, 0.120
# A sample this far below the clip's peak counts as silence for trimming.
SILENCE_BELOW_PEAK_DB = 40.0
AUDIO_EXTS = (".mp3", ".wav", ".ogg", ".flac")
TSV_ROW = re.compile(r"^([a-z0-9_]+)\t(.*)$")


def speaking_rule_ids() -> set[str]:
    """Rules with a spoken callout: the only ones a pack line can play for."""
    return {r["id"] for r in json.loads(RULES.read_text(encoding="utf-8"))["rules"] if r.get("speech")}


def read_tsv(path: Path) -> dict[str, str]:
    """lines.tsv: `rule id<TAB>line` per row; blank rows and `#` comments are skipped."""
    out: dict[str, str] = {}
    for row in path.read_text(encoding="utf-8").splitlines():
        if not row.strip() or row.lstrip().startswith("#"):
            continue
        m = TSV_ROW.match(row.rstrip("\r"))
        if m:
            out[m.group(1)] = m.group(2).strip().strip('"')
    return out


def read_source_lines(src: Path) -> dict[str, str]:
    if (src / "LINES.md").is_file():
        return read_lines(src / "LINES.md")
    if (src / "lines.tsv").is_file():
        return read_tsv(src / "lines.tsv")
    return {}


def plan_clips(names: list[str], speaking: set[str], lines: dict[str, str]) -> dict:
    """Which recordings make the pack. `names`: file names in the source folder.

    clips: rule id -> file name; no_rule: recordings with no rule that speaks (stop the build);
    duplicate: a rule recorded twice (stop); no_clip: rules that speak with no recording (listed);
    no_line: clips without words in LINES.md/lines.tsv; line_no_clip: words without a clip.
    """
    clips: dict[str, str] = {}
    no_rule: list[str] = []
    duplicate: list[str] = []
    for n in sorted(names):
        stem, dot, ext = n.rpartition(".")
        if not dot or f".{ext.lower()}" not in AUDIO_EXTS:
            continue
        if stem not in speaking:
            no_rule.append(n)
        elif stem in clips:
            duplicate.append(stem)
        else:
            clips[stem] = n
    return {
        "clips": clips,
        "no_rule": no_rule,
        "duplicate": sorted(set(duplicate)),
        "no_clip": sorted(speaking - clips.keys()),
        "no_line": sorted(r for r in clips if not lines.get(r)),
        "line_no_clip": sorted(r for r in lines if r not in clips),
    }


def parse_ebur128(stderr: str) -> tuple[float | None, float | None]:
    """Integrated loudness (LUFS) and true peak (dBFS) from ffmpeg's ebur128 summary."""
    integrated = peak = None
    section = None
    for ln in stderr.splitlines():
        s = ln.strip()
        if s.startswith("Integrated loudness"):
            section = "I"
        elif s.startswith("True peak"):
            section = "TP"
        elif section == "I" and s.startswith("I:"):
            integrated = float(s.split()[1])
        elif section == "TP" and s.startswith("Peak:"):
            peak = float(s.split()[1])
    return integrated, peak


def speech_bounds(samples, rate: int = SAMPLE_RATE) -> tuple[float, float]:
    """Start and end (seconds) of the words: first and last sample within SILENCE_BELOW_PEAK_DB of
    the peak, padded by TRIM_BEFORE_S / TRIM_AFTER_S and kept inside the clip."""
    n = len(samples)
    peak = max((abs(x) for x in samples), default=0.0)
    if n == 0 or peak == 0.0:
        return 0.0, n / rate
    thr = peak * 10 ** (-SILENCE_BELOW_PEAK_DB / 20)
    first = next(i for i, x in enumerate(samples) if abs(x) > thr)
    last = n - 1 - next(i for i, x in enumerate(reversed(samples)) if abs(x) > thr)
    return max(0.0, first / rate - TRIM_BEFORE_S), min(n / rate, (last + 1) / rate + TRIM_AFTER_S)


def inside(path: Path, folder: Path) -> bool:
    """Whether `path` is `folder` or inside it, links resolved."""
    p, f = path.resolve(), folder.resolve()
    return p == f or f in p.parents


def need_ffmpeg() -> None:
    missing = [t for t in ("ffmpeg", "ffprobe") if shutil.which(t) is None]
    if missing:
        sys.exit(f"voice packs: {' and '.join(missing)} not found on PATH; install ffmpeg (https://ffmpeg.org) and run again")


def _run(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(args, capture_output=True, check=True)


def measure(path: Path) -> tuple[float | None, float | None]:
    r = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(path), "-af", "ebur128=peak=true", "-f", "null", "-"], capture_output=True, text=True)
    return parse_ebur128(r.stderr)


def duration(path: Path) -> float:
    out = _run("ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(path)).stdout
    return float(out.decode().strip())


def _encode(src: Path, start: float, end: float, gain_db: float, ceiling: float, out: Path) -> None:
    # Gain, a 4x-oversampled limiter at `ceiling` (linear), 5/20 ms fades at the cut points, Vorbis q5.
    af = (
        f"atrim=start={start:.4f}:end={end:.4f},asetpts=N/SR/TB,volume={gain_db:.3f}dB,"
        f"aresample={SAMPLE_RATE * 4},alimiter=limit={ceiling:.4f}:attack=5:release=50:level=false,"
        f"aresample={SAMPLE_RATE},afade=t=in:d=0.005,areverse,afade=t=in:d=0.02,areverse"
    )
    _run("ffmpeg", "-y", "-v", "error", "-i", str(src), "-af", af, "-ac", "1", "-ar", str(SAMPLE_RATE), "-c:a", "libvorbis", "-q:a", "5", "-map_metadata", "-1", str(out))


def process_clip(src: Path, out: Path, work: Path) -> dict:
    """Trim, normalise and encode one recording; measured again after encoding."""
    raw = _run("ffmpeg", "-v", "error", "-i", str(src), "-ac", "1", "-ar", str(SAMPLE_RATE), "-f", "f32le", "-").stdout
    pcm = array.array("f")
    pcm.frombytes(raw[: len(raw) // 4 * 4])
    start, end = speech_bounds(pcm)
    cut = work / f"{out.stem}.flac"
    _run("ffmpeg", "-y", "-v", "error", "-i", str(src), "-af", f"atrim=start={start:.4f}:end={end:.4f}", "-ac", "1", "-ar", str(SAMPLE_RATE), str(cut))
    lufs, _ = measure(cut)
    if lufs is None or lufs == float("-inf"):
        raise ValueError("silent or unreadable")
    gain = LOUDNESS_LUFS - lufs
    ceiling = 10 ** ((TRUE_PEAK_DBFS - 0.5) / 20)
    i = tp = None
    for _ in range(6):
        _encode(src, start, end, gain, ceiling, out)
        i, tp = measure(out)
        if i is None or tp is None:
            raise ValueError("could not measure the encoded clip")
        if abs(i - LOUDNESS_LUFS) <= 0.15 and tp <= TRUE_PEAK_DBFS:
            break
        if tp > TRUE_PEAK_DBFS:
            ceiling *= 10 ** (-0.5 / 20)
        else:
            gain += LOUDNESS_LUFS - i
    if tp is None or tp > TRUE_PEAK_DBFS:
        raise ValueError(f"true peak {tp} dBFS over {TRUE_PEAK_DBFS}")
    return {"seconds": round(duration(out), 2), "lufs": i, "true_peak": tp}


def cmd_build(a: argparse.Namespace) -> None:
    src: Path = a.src
    pid: str = a.id
    if not PACK_ID.match(pid) or pid == "system":
        sys.exit("bad pack id: 1-32 of a-z, 0-9, _ (not 'system')")
    if not src.is_dir():
        sys.exit(f"{src}: not a folder")
    if inside(src, VOICE / pid):
        sys.exit(f"{src}: the recordings are inside {rel(VOICE / pid)}, which build replaces; keep them elsewhere")
    lines = read_source_lines(src)
    plan = plan_clips([p.name for p in src.iterdir() if p.is_file()], speaking_rule_ids(), lines)
    if plan["no_rule"] or plan["duplicate"]:
        sys.exit(
            "voice packs: fix the recordings first\n"
            + "".join(f"  {n}: no Codex rule with a spoken callout by that id\n" for n in plan["no_rule"])
            + "".join(f"  {r}: recorded more than once\n" for r in plan["duplicate"])
        )
    if not plan["clips"]:
        sys.exit(f"{src}: no recordings named <rule id>{'|'.join(AUDIO_EXTS)}")
    for r in plan["no_line"]:
        print(f"warning: {r}: no words in LINES.md/lines.tsv (the picker shows none)")
    for r in plan["line_no_clip"]:
        print(f"warning: {r}: words but no recording (left out)")
    need_ffmpeg()
    dest = VOICE / pid
    if dest.exists():
        if not a.force:
            sys.exit(f"{rel(dest)} exists; --force replaces it")
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    failed = []
    with tempfile.TemporaryDirectory() as tmp:
        for rid, name in sorted(plan["clips"].items()):
            try:
                r = process_clip(src / name, dest / f"{rid}.ogg", Path(tmp))
            except (ValueError, subprocess.CalledProcessError) as e:
                (dest / f"{rid}.ogg").unlink(missing_ok=True)
                failed.append(rid)
                print(f"FAILED {rid}: {e}")
                continue
            long_ = "  LONG" if r["seconds"] > MAX_SECONDS else ""
            print(f"{rid:24} {r['seconds']:5.2f} s  {r['lufs']:6.1f} LUFS  {r['true_peak']:5.1f} dBTP{long_}")
    meta = {"name": a.name, "author": a.author, "kind": "voice", "category": a.category, "explicit": a.explicit}
    if a.voice:
        meta["voice"] = a.voice
    (dest / "pack.json").write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    done = sorted(set(plan["clips"]) - set(failed))
    md = [
        f"# {a.name} voice pack: spoken lines",
        "",
        "One Ogg Vorbis file per Codex alert rule id, `<rule id>.ogg`. Voice lines by",
        f"\"{a.voice or a.name}\". Rules without a line here use the",
        "fallback in docs/plans/specs/alert-sounds.md (this computer's voice).",
        "",
        "| Rule id | Line |",
        "|---|---|",
    ] + [f'| `{r}` | "{lines.get(r, "")}" |' for r in done]
    (dest / "LINES.md").write_text("\n".join(md) + "\n", encoding="utf-8")
    print(f"{len(done)} lines in {rel(dest)}; {len(failed)} failed")
    if plan["no_clip"]:
        print(f"rules with a callout and no line (this computer's voice speaks them): {', '.join(plan['no_clip'])}")
    cmd_index(False)
    if failed:
        sys.exit(1)


def cmd_check(pid: str, max_seconds: float) -> None:
    d = VOICE / pid
    if not d.is_dir():
        sys.exit(f"no pack {pid}")
    need_ffmpeg()
    bad = 0
    for f in sorted(d.glob("*.ogg")):
        i, tp = measure(f)
        s = duration(f)
        flags = []
        if s > max_seconds:
            flags.append(f"over {max_seconds:g} s")
        if i is None or abs(i - LOUDNESS_LUFS) > LOUDNESS_TOLERANCE:
            flags.append(f"loudness off {LOUDNESS_LUFS:g} LUFS")
            bad += 1
        if tp is None or tp > TRUE_PEAK_DBFS:
            flags.append(f"true peak over {TRUE_PEAK_DBFS:g} dBFS")
            bad += 1
        print(f"{f.stem:24} {s:5.2f} s  {i if i is not None else float('nan'):6.1f} LUFS  {tp if tp is not None else float('nan'):5.1f} dBTP  {'; '.join(flags)}")
    if bad:
        sys.exit(f"{pid}: {bad} loudness or true-peak problem(s)")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    i = sub.add_parser("index")
    i.add_argument("--check", action="store_true")
    m = sub.add_parser("import")
    m.add_argument("src", type=Path)
    m.add_argument("id")
    m.add_argument("--category", required=True, choices=CATEGORIES)
    m.add_argument("--explicit", action="store_true")
    m.add_argument("--legacy", action="store_true")
    b = sub.add_parser("build")
    b.add_argument("src", type=Path)
    b.add_argument("id")
    b.add_argument("--name", required=True)
    b.add_argument("--category", required=True, choices=CATEGORIES)
    b.add_argument("--author", required=True, help="who made the lines and with what, for the credits")
    b.add_argument("--voice", help="the voice's own name, for the credits")
    b.add_argument("--explicit", action="store_true", help="strong language: marked, never the default")
    b.add_argument("--force", action="store_true", help="replace an existing pack folder")
    c = sub.add_parser("check")
    c.add_argument("id")
    c.add_argument("--max-seconds", type=float, default=MAX_SECONDS)
    a = ap.parse_args()
    if a.cmd == "index":
        cmd_index(a.check)
    elif a.cmd == "build":
        cmd_build(a)
    elif a.cmd == "check":
        cmd_check(a.id, a.max_seconds)
    else:
        cmd_import(a.src, a.id, a.category, a.explicit, a.legacy)


if __name__ == "__main__":
    main()
