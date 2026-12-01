import os
import shutil
import sys
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

ROOT = Path(__file__).resolve().parents[1]
FIX = Path(__file__).resolve().parent / "fixtures"
sys.path.insert(0, str(ROOT))

import pytest  # noqa: E402

from launch_vi_app.config import load_config  # noqa: E402
from launch_vi_app.model import load_catalog  # noqa: E402


@pytest.fixture(scope="session")
def catalog():
    return load_catalog(ROOT / "versions.json", ROOT / "settings.json", FIX)


@pytest.fixture
def fix():
    return FIX


@pytest.fixture
def pc(tmp_path):
    """A fake PC tree in tmp_path with the fixture runs, queue and launchers."""
    tools = tmp_path / "tools"
    launchers = tools / "play-launchers"
    runs = tmp_path / "runs"
    for d in (tools, launchers, runs, tmp_path / "fresh-play", tmp_path / "pulls", tmp_path / "vm-out"):
        d.mkdir(parents=True, exist_ok=True)
    for f in ("jon-best1130-notwin.ps1", "playbest1130-series-s.cmd", "jon-t331play-notwin.ps1", "jon-stack1-notwin.ps1", "playt331-series-s.cmd", "playstack1-series-s.cmd", "jon-t1opt3-notwin.ps1", "jon-t1opt8-notwin.ps1", "jon-tonight-t306.ps1", "playt1opt3-series-s.cmd", "playt1opt13-series-s.cmd", "playt306-series-s.cmd"):
        shutil.copy(FIX / f, launchers / f)
    shutil.copy(FIX / "auto-queue-sample.txt", tools / "auto-queue.txt")
    src_runs = FIX / "runs"
    if src_runs.exists():
        shutil.copytree(src_runs, runs, dirs_exist_ok=True)
    cfg = load_config(ROOT / "config.json", overrides={
        "tools_dir": str(tools),
        "play_launchers_dir": str(launchers),
        "queue_file": str(tools / "auto-queue.txt"),
        "runs_dir": str(runs),
        "done_file": str(runs / "auto-test-done.txt"),
        "runner_log": str(runs / "auto-test.log"),
        "play_data_dir": str(tmp_path / "fresh-play"),
        "play_data_root": str(tmp_path / "play-data"),
        "fresh_template": str(tmp_path / "fresh-start-template"),
        "menu_file": str(tmp_path / "t1-home" / "victory-settings.txt"),
        "recordings_dir": str(tmp_path / "recordings"),
        "play_scripts_dir": str(tmp_path / "plays"),
        "state_file": str(tmp_path / "state.json"),
        "pulls_file": str(tmp_path / "pulls.json"),
        "pulls_dir": str(tmp_path / "pulls"),
        "vm_out_dir": str(tmp_path / "vm-out"),
        "protected_paths": [str(tmp_path / "vm-out" / "t1opt3"), str(tmp_path / "fresh-play")],
    })
    return cfg
