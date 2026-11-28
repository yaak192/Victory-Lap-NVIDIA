"""Run results: summary.json, the per-second CSV, the runner log and the PC busy header."""
from __future__ import annotations

import csv
import fnmatch
import json
import re
import time
from collections import deque
from pathlib import Path

from .benchq import parse_line, read_lines

RUN_RE = re.compile(r"^\d\d:\d\d:\d\d run (\S+) \(")
END_RE = re.compile(r"^\d\d:\d\d:\d\d (?:end (\S+);|run (\S+) failed)")


def load_summary(path: Path) -> dict | None:
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def _get(d: dict | None, *keys):
    for k in keys:
        if not isinstance(d, dict):
            return None
        d = d.get(k)
    return d


def pair_metrics(s: dict | None) -> dict:
    return {
        "fps_med": _get(s, "steady", "fps_med"),
        "frame_ms_at_6k": _get(s, "steady", "frame_ms_at_6k"),
        "free_low_mib": _get(s, "memory", "free_low_mib"),
        "pages_p95": _get(s, "memory", "pages_p95"),
    }


def session_stats(s: dict | None) -> dict:
    free = _get(s, "memory", "free_low_mib")
    fps_avg = _get(s, "whole", "fps")
    if fps_avg is None:
        fps_avg = _get(s, "windows", "fps")
    return {
        "run": _get(s, "run"),
        "fps_avg": fps_avg,
        "fps_med": _get(s, "steady", "fps_med"),
        "free_low_gb": round(free / 1024, 1) if isinstance(free, (int, float)) else None,
        "pages_p95": _get(s, "memory", "pages_p95"),
        "frame_ms_at_6k": _get(s, "steady", "frame_ms_at_6k"),
    }


def newest_summary(runs_dir: Path) -> Path | None:
    try:
        found = list(Path(runs_dir).glob("victory-*/summary.json"))
    except OSError:
        return None
    best, best_t = None, -1.0
    for p in found:
        try:
            t = p.stat().st_mtime
        except OSError:
            continue
        if t > best_t:
            best, best_t = p, t
    return best


def find_per_second_csv(run_dir: Path, patterns: list[str]) -> Path | None:
    try:
        names = sorted(p.name for p in Path(run_dir).iterdir() if p.is_file())
    except OSError:
        return None
    for pat in patterns:
        for n in names:
            if fnmatch.fnmatch(n.lower(), pat.lower()):
                return Path(run_dir) / n
    return None


def read_per_second(path: Path, max_points: int = 120):
    """fps and free RAM (GB) per second from a CSV: the first column with 'fps' and the first with 'free'.
    None when the columns are not there."""
    try:
        with open(path, newline="", encoding="utf-8-sig", errors="replace") as f:
            rows = list(csv.reader(f))
    except OSError:
        return None
    if len(rows) < 2:
        return None
    head = [h.strip().lower() for h in rows[0]]
    fi = next((i for i, h in enumerate(head) if "fps" in h), None)
    ri = next((i for i, h in enumerate(head) if "free" in h), None)
    if fi is None or ri is None:
        return None
    scale = 1.0 if "gb" in head[ri] else 1 / 1024
    fps, free = [], []
    for r in rows[1:]:
        try:
            a, b = float(r[fi]), float(r[ri]) * scale
        except (ValueError, IndexError):
            continue
        fps.append(a)
        free.append(b)
    if not fps:
        return None
    if len(fps) > max_points:
        step = len(fps) / max_points
        idx = [int(i * step) for i in range(max_points)]
        fps = [fps[i] for i in idx]
        free = [free[i] for i in idx]
    return fps, free


def tail(path: Path, n: int) -> list[str]:
    try:
        with open(path, encoding="utf-8-sig", errors="replace") as f:
            return [x.rstrip("\r\n") for x in deque(f, maxlen=n)]
    except OSError:
        return []


def current_run(log_lines: list[str]) -> str | None:
    """The run the runner is on: the last 'run X (' line with no 'end X' after it."""
    cur = None
    for line in log_lines:
        m = RUN_RE.match(line)
        if m:
            cur = m.group(1)
            continue
        m = END_RE.match(line)
        if m and cur and (m.group(1) or m.group(2)) == cur:
            cur = None
    return cur


def _summary_for(runs_dir: Path, name: str, done: list[str]) -> dict | None:
    # A run filed under name-2, -3 (the name was taken) follows it in the done list.
    cands = [name] + [d for d in done if re.fullmatch(re.escape(name) + r"-\d+", d)]
    for c in reversed(cands):
        s = load_summary(Path(runs_dir) / f"victory-{c}" / "summary.json")
        if s is not None:
            return s
    return None


def last_pair_results(queue_lines: list[str], done: list[str], runs_dir: Path) -> dict | None:
    """The last finished pair (by the done list) and each arm's numbers from its summary.json."""
    parsed = [parse_line(x) for x in queue_lines if x and not x.startswith("#")]
    by_name = {p["name"]: p for p in parsed}
    for name in reversed(done):
        p = by_name.get(name)
        if not p or not p["meta"].get("pair"):
            continue
        pair, rep = p["meta"]["pair"], p["meta"].get("repeat")
        arms = [q for q in parsed if q["meta"].get("pair") == pair and q["meta"].get("repeat") == rep]
        out = []
        for q in arms:
            s = _summary_for(runs_dir, q["name"], done)
            out.append({"name": q["name"], "arm": q["meta"].get("arm", ""), "done": q["name"] in done,
                        "metrics": pair_metrics(s), "summary": s is not None})
        return {"pair": pair, "repeat": rep, "arms": out}
    return None


def suite_flags(runs_dir: Path, minutes: int = 90, now: float | None = None) -> list[str]:
    now = now or time.time()
    out = []
    try:
        for p in sorted(Path(runs_dir).glob("suite-wait-*")):
            try:
                if now - p.stat().st_mtime < minutes * 60:
                    out.append(p.name)
            except OSError:
                pass
    except OSError:
        pass
    return out


def pc_busy(game: bool, flags: list[str], current: str | None) -> tuple[bool, str]:
    why = []
    if game:
        why.append("game running")
    if flags:
        why.append(f"suite waits for the card ({', '.join(flags)})")
    if current:
        why.append(f"runner on {current}")
    if not why:
        return False, "PC free"
    return True, "PC busy: " + " · ".join(why)
