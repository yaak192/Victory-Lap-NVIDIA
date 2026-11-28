"""The header's hardware facts: GPU and VRAM (nvidia-smi), CPU and RAM. Local only."""
from __future__ import annotations

import ctypes
import json
import os
import re
import subprocess

NO_WINDOW = 0x08000000 if os.name == "nt" else 0


def parse_nvidia_smi(text: str):
    line = next((x for x in text.splitlines() if x.strip()), "")
    if "," not in line:
        return None
    name, _, mem = line.rpartition(",")
    name = re.sub(r"^NVIDIA\s+", "", name.strip())
    name = re.sub(r"^GeForce\s+", "", name)
    try:
        gb = round(float(mem.strip()) / 1024)
    except ValueError:
        return None
    return name, gb


def short_cpu(name: str) -> str:
    n = re.sub(r"\((R|TM)\)", "", name)
    m = re.search(r"\b(i[3579]-\w+)", n)
    if m:
        return m.group(1)
    m = re.search(r"(Ryzen\s+\d+\s+\w+)", n)
    if m:
        return m.group(1)
    return re.sub(r"\s+", " ", n).strip()


def parse_cpu_json(text: str):
    d = json.loads(text)
    if isinstance(d, list):
        d = d[0]
    return short_cpu(d.get("Name", "")), int(d.get("NumberOfCores") or 0)


def ram_gb_text(total_bytes: int) -> str:
    gb = total_bytes / 1024 ** 3
    return f"{int(round(gb / 2) * 2) if gb > 6 else round(gb)} GB"


def _run(args, timeout=10) -> str:
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=timeout, creationflags=NO_WINDOW).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


def total_ram_bytes() -> int:
    if os.name != "nt":
        return 0

    class MS(ctypes.Structure):
        _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong), ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong), ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong), ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong), ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
    ms = MS()
    ms.dwLength = ctypes.sizeof(MS)
    ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(ms))
    return int(ms.ullTotalPhys)


def detect(cfg) -> dict:
    out = {"gpu": "no NVIDIA card found", "cpu": "—", "ram": "—"}
    g = parse_nvidia_smi(_run([cfg.get("nvidia_smi", "nvidia-smi"), "--query-gpu=name,memory.total",
                               "--format=csv,noheader,nounits"]))
    if g:
        out["gpu"] = f"{g[0]} · {g[1]} GB"
    txt = _run([cfg.get("powershell", "powershell"), "-NoProfile", "-Command",
                "Get-CimInstance Win32_Processor | Select-Object -First 1 Name,NumberOfCores | ConvertTo-Json -Compress"], 20)
    try:
        name, cores = parse_cpu_json(txt)
        out["cpu"] = f"{name} · {cores} cores" if cores else name
    except (ValueError, KeyError, IndexError, AttributeError):
        out["cpu"] = f"{os.cpu_count()} threads"
    ram = total_ram_bytes()
    if ram:
        out["ram"] = ram_gb_text(ram)
    return out
