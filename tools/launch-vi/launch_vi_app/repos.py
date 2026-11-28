"""REPOS: pull a repo into its own folder and hand it to the existing build path.

The pull (git clone/fetch) is the only thing in LAUNCH VI that uses the network.
Every pull lives in pulls_dir/<name>; Remove deletes only that folder and never a
protected path (the Stable build, the game folder, saves).
"""
from __future__ import annotations

import json
import os
import re
import shutil
import stat
import subprocess
import sys
from pathlib import Path

NAME_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,47}$")
URL_RE = re.compile(r"^(https://[A-Za-z0-9.-]+(:\d+)?/[A-Za-z0-9._~/-]+|git@[A-Za-z0-9.-]+:[A-Za-z0-9._~/-]+)$")
REF_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$")
NO_WINDOW = 0x08000000 if os.name == "nt" else 0
STEPS = ["Fetch code", "Build", "Tests", "Copy", "Result"]


def _slug(s: str) -> str:
    return re.sub(r"-+", "-", re.sub(r"[^a-z0-9]+", "-", s.lower())).strip("-")


def check_url(url: str):
    if not url or not URL_RE.match(url) or ".." in url:
        raise ValueError("Use an https:// or git@ address of a repo.")


def check_ref(ref: str):
    if not ref or not REF_RE.match(ref) or ".." in ref or ref.endswith((".lock", "/", ".")):
        raise ValueError("Use a branch name or a commit.")


def pull_name(url: str, ref: str) -> str:
    path = re.split(r"[/:]", url.rstrip("/"))
    path = [p for p in path if p]
    repo = re.sub(r"\.git$", "", path[-1]) if path else "repo"
    owner = path[-2] if len(path) >= 2 else ""
    if owner.endswith((".com", ".org", ".net")) or "@" in owner or owner in ("https", "http"):
        owner = ""
    name = _slug("-".join(x for x in (owner, repo, ref) if x)) or "pull"
    return name[:48].strip("-")


def pull_dir(cfg, name: str) -> Path:
    if not NAME_RE.match(name or ""):
        raise ValueError(f"bad pull name '{name}'")
    root = cfg.path("pulls_dir").resolve()
    d = (root / name).resolve()
    if d.parent != root:
        raise ValueError("a pull folder must sit right in the pulls folder")
    return d


def git_steps(cfg, url: str, ref: str, dest: Path, exists: bool) -> list[list[str]]:
    check_url(url)
    check_ref(ref)
    git = cfg.get("git", "git")
    d = str(dest)
    # check_url has ruled out a leading '-', so the url cannot pass as an option to set-url.
    first = ([git, "-C", d, "remote", "set-url", "origin", url] if exists
             else [git, "clone", "--no-checkout", "--", url, d])
    return [first,
            [git, "-C", d, "fetch", "origin", "--", ref],
            [git, "-C", d, "checkout", "--detach", "FETCH_HEAD"]]


def build_command(cfg, name: str) -> list[str]:
    return [cfg.fill(a, name=name, tools_dir=str(cfg.path("tools_dir"))) for a in cfg["build_command"]]


def build_status(cfg, name: str) -> str:
    out = cfg.path("vm_out_dir") / name
    if (out / "BUILD-FAILED").exists():
        return "failed"
    if (out / "victory.exe").exists():
        return "built"
    return "not built"


def progress_step(line: str) -> str | None:
    s = line.lower()
    if "test" in s:
        return "Tests"
    if "copy" in s or "copying" in s:
        return "Copy"
    if "compil" in s or "build" in s or "cargo" in s or "linking" in s:
        return "Build"
    return None


def _protected(cfg) -> list[Path]:
    out = []
    for p in cfg.get("protected_paths", []):
        try:
            out.append(Path(p).resolve())
        except OSError:
            pass
    return out


def remove_pull(cfg, name: str):
    d = pull_dir(cfg, name)
    for p in _protected(cfg):
        if d == p or p.is_relative_to(d) or d.is_relative_to(p):
            raise ValueError(f"{d} is protected: it is not a pull")
    if d.is_symlink():
        d.unlink()
        return

    def on_error(func, path, *_):
        # git keeps its pack files read-only on Windows
        os.chmod(path, stat.S_IWRITE)
        func(path)

    if d.exists():
        if sys.version_info >= (3, 12):
            shutil.rmtree(d, onexc=on_error)
        else:
            shutil.rmtree(d, onerror=on_error)
    forget_pull(cfg, name)


def load_pulls(cfg) -> list[dict]:
    try:
        data = json.loads(cfg.path("pulls_file").read_text(encoding="utf-8"))
        return [p for p in data if isinstance(p, dict) and "name" in p]
    except (OSError, ValueError):
        return []


def _write_pulls(cfg, pulls: list[dict]):
    p = cfg.path("pulls_file")
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(pulls, indent=1), encoding="utf-8")


def save_pull(cfg, entry: dict):
    pulls = [p for p in load_pulls(cfg) if p["name"] != entry["name"]]
    old = next((p for p in load_pulls(cfg) if p["name"] == entry["name"]), {})
    pulls.append({**old, **entry})
    _write_pulls(cfg, pulls)


def forget_pull(cfg, name: str):
    _write_pulls(cfg, [p for p in load_pulls(cfg) if p["name"] != name])


def run_process(args: list[str], log, cwd=None, env=None) -> int:
    """Run one command, feeding each output line to log. Returns the exit code."""
    try:
        p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
                             cwd=cwd, env=env, creationflags=NO_WINDOW)
    except OSError as e:
        log(f"could not start {args[0]}: {e}")
        return 127
    for line in p.stdout:
        log(line.rstrip())
    return p.wait()


def run_pull(cfg, url: str, ref: str, run=None, on_step=lambda s: None, log=lambda s: None) -> int:
    """Pull (clone or fetch) into the pull's own folder, then hand off to the build path."""
    check_url(url)
    check_ref(ref)
    name = pull_name(url, ref)
    dest = pull_dir(cfg, name)
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    benv = dict(os.environ, LAUNCH_VI_PULL_DIR=str(dest))
    injected = run is not None
    if not injected:
        def run(args, lg, build=False):
            if build:
                return run_process(args, lg, cwd=str(cfg.path("tools_dir").parent), env=benv)
            return run_process(args, lg, env=env)
    save_pull(cfg, {"name": name, "url": url, "ref": ref})
    on_step("Fetch code")
    cfg.path("pulls_dir").mkdir(parents=True, exist_ok=True)
    for args in git_steps(cfg, url, ref, dest, exists=(dest / ".git").exists()):
        log("$ " + " ".join(args))
        rc = run(args, log)
        if rc != 0:
            log(f"git ended with {rc}")
            on_step("Failed")
            return rc
    commit = ""
    try:
        if injected:
            raise OSError("no git in a dry run")
        commit = subprocess.run([cfg.get("git", "git"), "-C", str(dest), "rev-parse", "--short=8", "HEAD"],
                                capture_output=True, text=True, timeout=20, creationflags=NO_WINDOW).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    if commit:
        save_pull(cfg, {"name": name, "commit": commit})
    on_step("Build")
    seen = {"Build"}

    def build_log(line):
        log(line)
        s = progress_step(line)
        if s and s not in seen:
            seen.add(s)
            on_step(s)

    args = build_command(cfg, name)
    log("$ " + " ".join(args))
    rc = run(args, build_log) if injected else run(args, build_log, build=True)
    on_step("Result")
    return rc
