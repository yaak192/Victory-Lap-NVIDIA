"""TEST BENCH: A/B lines for tools\\auto-queue.txt in the runner's format.

    name|launcher|jon-drive|480 or 900|extras,meta

The runner splits the last field on commas, so nothing in it may hold a comma.
The checks mirror Test-QueueLine in runner-lib.ps1 and add LAUNCH VI's own rules.
"""
from __future__ import annotations

import re
from pathlib import Path

META_KEYS = ("ticket", "arm", "pair", "repeat", "spot", "touch", "tuned")
NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]*$")
KEY_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
ROUTE = "jon-drive"
SECONDS = (480, 900)


class QueueLineError(ValueError):
    pass


def check_queue_line(line: str) -> list[str]:
    """A queue line's problems, as the runner's Test-QueueLine sees them (empty when it can run)."""
    why = []
    f = line.split("|")
    if len(f) < 4:
        return ["fewer than 4 fields"]
    if not f[0]:
        why.append("no name")
    if not f[1]:
        why.append("no launcher")
    if not f[2]:
        why.append("no route")
    try:
        n = int(f[3])
        ok = 30 <= n <= 7200 and f[3].strip() == f[3]
    except ValueError:
        ok = False
    if not ok:
        why.append(f"seconds '{f[3]}' is not a whole number from 30 to 7200")
    if len(f) > 4 and f[4]:
        for e in f[4].split(","):
            if not e:
                continue
            k, sep, v = e.partition("=")
            if not sep or v == "":
                why.append(f"extra '{e}' has no value (use NAME=VALUE; + inside values)")
            elif not KEY_RE.match(k):
                why.append(f"extra '{e}' has a bad name")
    return why


def _clean(text: str, what: str) -> str:
    text = str(text)
    if "," in text:
        raise QueueLineError(f"{what} '{text}' has a comma: the runner splits extras on commas")
    if "|" in text:
        raise QueueLineError(f"{what} '{text}' has a '|': the runner splits fields on it")
    if "\n" in text or "\r" in text:
        raise QueueLineError(f"{what} has a line break")
    if not text.isascii():
        raise QueueLineError(f"{what} '{text}' is not plain ASCII (the runner files are ASCII)")
    return text


def format_queue_line(name: str, launcher: str, route: str, seconds: int, extras: list[str], meta: dict) -> str:
    if not NAME_RE.match(name or ""):
        raise QueueLineError(f"bad run name '{name}'")
    _clean(launcher, "launcher")
    _clean(route, "route")
    if int(seconds) not in SECONDS:
        raise QueueLineError(f"seconds must be 480 or 900, not {seconds}")
    parts = []
    for e in extras:
        _clean(e, "extra")
        k, sep, v = e.partition("=")
        if not sep or not v or not KEY_RE.match(k):
            raise QueueLineError(f"extra '{e}' must be NAME=VALUE")
        if k.upper().startswith("XCL_"):
            raise QueueLineError("XCL_* switches are never queued: the network stays off")
        if k in META_KEYS:
            raise QueueLineError(f"'{k}' is a run field, not a switch")
        parts.append(e)
    for k, v in meta.items():
        if k not in META_KEYS:
            raise QueueLineError(f"'{k}' is not a run field the runner knows")
        _clean(v, f"meta {k}")
        if v == "":
            raise QueueLineError(f"meta {k} is empty")
        parts.append(f"{k}={v}")
    line = f"{name}|{launcher}|{route}|{int(seconds)}|{','.join(parts)}"
    bad = check_queue_line(line)
    if bad:
        raise QueueLineError("; ".join(bad))
    return line


def parse_line(line: str) -> dict:
    f = line.split("|")
    extras = f[4].split(",") if len(f) > 4 and f[4] else []
    settings, meta = [], {}
    for e in extras:
        if not e:
            continue
        k, _, v = e.partition("=")
        if k in META_KEYS:
            meta[k] = v
        elif k != "GATE_AFTER":
            settings.append(e)
    try:
        seconds = int(f[3]) if len(f) > 3 else None
    except ValueError:
        seconds = None
    return {"name": f[0], "launcher": f[1] if len(f) > 1 else "", "route": f[2] if len(f) > 2 else "",
            "seconds": seconds, "settings": settings, "meta": meta, "line": line}


def read_lines(path: Path) -> list[str]:
    try:
        return Path(path).read_text(encoding="utf-8-sig", errors="replace").splitlines()
    except OSError:
        return []


def read_done(path: Path) -> list[str]:
    return [x.strip() for x in read_lines(path) if x.strip()]


def pending_queue(queue_lines: list[str], done: list[str]) -> list[str]:
    """auto-queue.txt minus the done list, in order (comments and blank lines left out), as the runner picks them."""
    finished = set(done)
    return [x for x in queue_lines if x and not x.startswith("#") and x.split("|")[0] not in finished]


def next_repeat(pair: str, queue_lines: list[str], done: list[str]) -> int:
    used = 0
    pat = re.compile(rf"^{re.escape(pair)}-(?:on|off)-(\d+)(?:-\d+)?$")
    for n in [x.split("|")[0] for x in queue_lines if x and not x.startswith("#")] + list(done):
        m = pat.match(n)
        if m:
            used = max(used, int(m.group(1)))
    for x in queue_lines:
        if x and not x.startswith("#"):
            p = parse_line(x)
            if p["meta"].get("pair") == pair and p["meta"].get("repeat", "").isdigit():
                used = max(used, int(p["meta"]["repeat"]))
    return used + 1


def make_pair_lines(bench: dict, seconds: int, route_label: str, queue_lines: list[str], done: list[str]) -> list[str]:
    """The on line and the off line of one A/B pair."""
    if bench.get("coming"):
        raise QueueLineError(f"{bench['label']} is coming: its switches are not in a build yet")
    pair = bench["pair"]
    n = next_repeat(pair, queue_lines, done)
    story = route_label.lower().startswith("story")
    where = f"{'story' if story else 'cafe'} {int(seconds) // 60} min"
    label = _clean(bench["label"], "setting name")
    lines = []
    for arm, tag, extras in (("B", "on", bench.get("on", [])), ("A", "off", bench.get("off", []))):
        meta = {"ticket": str(bench.get("ticket", "266")), "arm": f"{arm} {label} {tag} {where}", "pair": pair, "repeat": str(n)}
        if story:
            meta["touch"] = "jon"
        lines.append(format_queue_line(f"{pair}-{tag}-{n}", bench["launcher"], ROUTE, seconds, list(extras), meta))
    return lines


def append_lines(path: Path, lines: list[str]):
    """Append to the queue as the runner's files are written: ASCII, CRLF, never touching earlier lines."""
    path = Path(path)
    for line in lines:
        bad = check_queue_line(line)
        if bad or not line.isascii():
            raise QueueLineError(f"not a queue line: {line} ({'; '.join(bad) or 'not ASCII'})")
    prefix = b""
    if path.exists() and path.stat().st_size:
        with open(path, "rb") as f:
            f.seek(-1, 2)
            if f.read(1) not in (b"\n",):
                prefix = b"\r\n"
    data = prefix + b"".join(line.encode("ascii") + b"\r\n" for line in lines)
    with open(path, "ab") as f:
        f.write(data)
