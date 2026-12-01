"""PLAY: write a launcher like jon-t1opt3-notwin.ps1 and start it.

The written script does what the PC launchers do: refuse when the game runs,
clear old VICTORY_* switches, force XCL_NETWORK=0, copy the start data, start
the recorders, then call tools\\victory-run.ps1 -Name <name> -Play -Set <set>
-Victory <cmd> and the run summary at the end.
"""
from __future__ import annotations

import csv
import datetime as dt
import io
import os
import re
import subprocess
from pathlib import Path

from .model import Selection, is_game_switch

CREATE_NEW_CONSOLE = 0x00000010
CREATE_NO_WINDOW = 0x08000000


class GameRunning(RuntimeError):
    pass


def parse_launcher_set(text: str) -> list[str]:
    """The $Set = @( ... ) block of a launcher, the way auto-test.ps1 reads it."""
    i = text.find("$Set = @(")
    if i < 0:
        raise ValueError("no $Set block")
    j = text.find("\n)", i)
    if j < 0:
        raise ValueError("no end of the $Set block")
    out = []
    for line in text[i + len("$Set = @("):j].splitlines():
        s = line.strip()
        if not s or s.startswith("#"):
            continue
        for m in re.finditer(r"'((?:[^']|'')*)'", s):
            out.append(m.group(1).replace("''", "'"))
    return out


def parse_tasklist(text: str) -> list[str]:
    names = []
    for row in csv.reader(io.StringIO(text)):
        if row and row[0] and not row[0].startswith("INFO:"):
            names.append(row[0])
    return names


def list_processes() -> list[str]:
    try:
        out = subprocess.run(["tasklist", "/FO", "CSV", "/NH"], capture_output=True, text=True, timeout=15,
                             creationflags=CREATE_NO_WINDOW if os.name == "nt" else 0).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return parse_tasklist(out)


def game_running(processes, name: str = "victory.exe") -> bool:
    n = name.lower()
    return any(p.lower() == n for p in processes)


def clean_env(environ) -> dict:
    """The environment for the launcher: no old VICTORY_* or XCL_* left, the network off."""
    env = {k: v for k, v in environ.items() if not k.upper().startswith(("VICTORY_", "XCL_"))}
    env["XCL_NETWORK"] = "0"
    return env


def _q(s: str) -> str:
    return "'" + str(s).replace("'", "''") + "'"


CONTINUE = "Continue last play"


def data_lines(cfg, start: str) -> str:
    """Where the game keeps its saves this session (Jon 21:55 2026-11-28: the shared fresh-play folder had
    picked up saves, so "the beginning" resumed an old game). From the beginning: a new folder copied from the
    clean template (settings only, no saves). Continue: the newest session folder, or a fresh copy if none."""
    root = _q(cfg.path("play_data_root"))
    tpl = _q(cfg.path("fresh_template"))
    fresh = f"$data = Join-Path {root} $name; Copy-Item {tpl} $data -Recurse"
    lines = [f"if (-not (Test-Path {tpl})) {{ throw 'clean start template missing' }}",
             f"New-Item -ItemType Directory -Force {root} | Out-Null", "$data = $null"]
    if start == CONTINUE:
        lines.append(f"$data = (Get-ChildItem {root} -Directory | Sort-Object CreationTime | Select-Object -Last 1).FullName")
    lines.append(f"if (-not $data) {{ {fresh} }}")
    lines.append('"play data: $data" | Out-Host')
    return "\n".join(lines)


def make_play_script(name: str, switch_set: list[str], cfg, cmd_path: str, start: str = "") -> str:
    switches = [s for s in switch_set if is_game_switch(s.partition("=")[0])]
    set_lines = ",\n".join("    " + _q(s) for s in switches)
    tools = str(cfg.path("tools_dir"))
    launchers = str(cfg.path("play_launchers_dir"))
    runs = str(cfg.path("runs_dir"))
    return f"""# Written by LAUNCH VI for one play session ({name}). Same steps as jon-t1opt3-notwin.ps1.
$ErrorActionPreference = 'Continue'
if (Get-Process victory -ErrorAction SilentlyContinue) {{ throw 'a game is running' }}
Get-ChildItem env:VICTORY_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue
Get-ChildItem env:XCL_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue
$env:XCL_NETWORK = '0'
$name = {_q(name)}
{data_lines(cfg, start)}
$env:VICTORY_MENU_FILE = {_q(cfg.path('menu_file'))}; New-Item -ItemType Directory -Force (Split-Path $env:VICTORY_MENU_FILE) | Out-Null
$env:VICTORY_DATA_DIR = $data
$runs = {_q(runs)}
$tools = {_q(tools)}
$launchers = {_q(launchers)}
$rec = {_q(cfg.path('recordings_dir'))}; New-Item -ItemType Directory -Force $rec | Out-Null
Copy-Item $data "$rec\\$name-saves" -Recurse
$env:VICTORY_INPUT_RECORD = "$rec\\$name.txt"
$env:VICTORY_DRAW_RANK = "$runs\\victory-$name-rank.txt"
$Set = @(
{set_lines}
)
$vram = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$tools\\vram-watch.ps1", '-Out', "$runs\\victory-$name-vram.csv", '-Every', '5'
$perf = Start-Process typeperf -PassThru -WindowStyle Hidden -ArgumentList '"\\Processor(_Total)\\% Processor Time"','"\\Memory\\Pages/sec"','"\\Memory\\Available MBytes"','"\\Memory\\Committed Bytes"','"\\Paging File(_Total)\\% Usage"','"\\PhysicalDisk(_Total)\\Disk Bytes/sec"','"\\Process(victory)\\% Processor Time"','"\\Process(victory)\\Working Set"','"\\Process(victory)\\Private Bytes"','-si','5','-f','CSV','-o',"$runs\\victory-$name-counters.csv",'-y'
$threads = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$launchers\\thread-log.ps1", '-Out', "$runs\\victory-$name-threads"
$gpu = Start-Process nvidia-smi -PassThru -WindowStyle Hidden -ArgumentList 'dmon', '-s', 'pucmt', '-d', '5', '-o', 'T' -RedirectStandardOutput "$runs\\victory-$name-gpu.txt"
try {{
    & "$tools\\victory-run.ps1" -Name $name -Play -Set $Set -Victory {_q(cmd_path)}
}} finally {{
    Stop-Process -Id $vram.Id, $perf.Id, $threads.Id, $gpu.Id -ErrorAction SilentlyContinue
    python -I "$tools\\run-summary.py" $name *> "$runs\\victory-$name-summary-console.txt"
    "session $name over $(Get-Date -Format o)" | Out-File "$runs\\launch-vi-sessions.log" -Append -Encoding ascii
}}
"""


def session_name(version_id: str, now: dt.datetime | None = None) -> str:
    now = now or dt.datetime.now()
    return f"launch-vi-{version_id}-{now:%m%d-%H%M}"


def start_play(sel: Selection, cfg, processes=None, popen=subprocess.Popen, now: dt.datetime | None = None):
    """Refuse when the game runs; otherwise write the session's launcher and start it. Returns (name, script path)."""
    procs = list_processes() if processes is None else processes
    if game_running(procs, cfg.get("game_process", "victory.exe")):
        raise GameRunning("The game is already running: PLAY starts nothing until it is closed.")
    name = session_name(sel.version_id, now)
    cmd = cfg.path("play_launchers_dir") / sel.version.cmd
    if not cmd.is_file():
        raise FileNotFoundError(f"no play launcher {cmd}")
    cmd_path = str(cmd)
    script = make_play_script(name, sel.switch_set(), cfg, cmd_path, sel.values.get("start", ""))
    out_dir = cfg.path("play_scripts_dir")
    out_dir.mkdir(parents=True, exist_ok=True)
    path = out_dir / f"{name}.ps1"
    # UTF-8 with a BOM so Windows PowerShell 5.1 reads any non-ASCII path right.
    path.write_text(script, encoding="utf-8-sig")
    args = [cfg.get("powershell", "powershell"), "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(path)]
    kw = {"env": clean_env(os.environ), "cwd": str(out_dir)}
    if os.name == "nt":
        kw["creationflags"] = CREATE_NEW_CONSOLE
    popen(args, **kw)
    return name, path
