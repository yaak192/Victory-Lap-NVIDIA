"""Start LAUNCH VI, or (--shots DIR) write an offscreen picture of every tab."""
from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from .config import APP_DIR, load_config
from .model import load_catalog


def main(argv=None):
    ap = argparse.ArgumentParser(prog="launch_vi.py", description="LAUNCH VI: Jon's launcher for the play builds.")
    ap.add_argument("--config", default=str(APP_DIR / "config.json"), help="config.json with every path")
    ap.add_argument("--shots", metavar="DIR", help="write a PNG of every tab offscreen and quit")
    ap.add_argument("--sample", action="store_true", help="with --shots: use the sample data in sample/")
    a = ap.parse_args(argv)
    if a.shots:
        os.environ["QT_QPA_PLATFORM"] = "offscreen"
    from PySide6.QtWidgets import QApplication

    from .ui.window import TABS, MainWindow

    overrides = None
    hardware = None
    if a.sample:
        overrides, hardware = sample_overrides()
    cfg = load_config(a.config, overrides)
    cat = load_catalog(APP_DIR / "versions.json", APP_DIR / "settings.json", cfg.path("play_launchers_dir"))
    app = QApplication.instance() or QApplication(sys.argv[:1])
    app.setApplicationName("LAUNCH VI")
    if a.shots:
        win = MainWindow(cfg, cat, hardware=hardware, poll=False, processes=lambda: [])
        win.show()
        win.refresh_status_now()
        out = Path(a.shots)
        out.mkdir(parents=True, exist_ok=True)
        for i, t in enumerate(TABS, 1):
            win.show_tab(t)
            if t == "Graphics":
                win.focus_id = "upscaler"
                win.render()
            if t == "Repos":
                win.repo_url, win.repo_ref = "https://github.com/someone/victory", "fix-shadows"
                win.repo_focus = "v:stable"
                win.render()
            app.processEvents()
            path = out / f"{i}-{t.lower().replace(' ', '-')}.png"
            win.grab().save(str(path))
            print(path)
        win.close()
        return 0
    win = MainWindow(cfg, cat)
    win.show()
    return app.exec()


def sample_overrides():
    """The sample PC tree in sample/ (example data for the pictures; never the real PC)."""
    s = APP_DIR / "sample"
    o = {
        "tools_dir": str(s / "tools"),
        "play_launchers_dir": str(s / "tools" / "play-launchers"),
        "queue_file": str(s / "tools" / "auto-queue.txt"),
        "runs_dir": str(s / "runs"),
        "done_file": str(s / "runs" / "auto-test-done.txt"),
        "runner_log": str(s / "runs" / "auto-test.log"),
        "play_scripts_dir": str(s / "plays"),
        "state_file": str(s / "state.json"),
        "pulls_file": str(s / "pulls.json"),
        "pulls_dir": str(s / "pulls"),
        "vm_out_dir": str(s / "vm-out"),
    }
    hw = {"gpu": "RTX 3080 · 10 GB", "cpu": "i9-12900F · 16 cores", "ram": "32 GB"}
    return o, hw
