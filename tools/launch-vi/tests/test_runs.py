"""summary.json, the done list, the runner log, the last pair and the PC busy header."""
import datetime as dt
import os
import time

from launch_vi_app import runs
from launch_vi_app.hardware import parse_cpu_json, parse_nvidia_smi, ram_gb_text, short_cpu


def test_summary_metrics(fix):
    s = runs.load_summary(fix / "summary.json")
    m = runs.pair_metrics(s)
    assert m == {"fps_med": 13.5, "frame_ms_at_6k": 74.57, "free_low_mib": 7305, "pages_p95": 2778}
    assert s["run"] == "t1opt3-thinoff-4"


def test_summary_missing_fields(tmp_path):
    p = tmp_path / "summary.json"
    p.write_text('{"run": "x", "steady": {"fps_med": 9}}', encoding="utf-8")
    m = runs.pair_metrics(runs.load_summary(p))
    assert m == {"fps_med": 9, "frame_ms_at_6k": None, "free_low_mib": None, "pages_p95": None}


def test_summary_broken(tmp_path):
    p = tmp_path / "summary.json"
    p.write_text("{not json", encoding="utf-8")
    assert runs.load_summary(p) is None


def test_session_stats(fix):
    st = runs.session_stats(runs.load_summary(fix / "summary.json"))
    assert st["fps_avg"] == 12.48 and st["fps_med"] == 13.5
    assert st["free_low_gb"] == 7.1


def test_newest_summary(tmp_path):
    for i, n in enumerate(["a", "b", "c"]):
        d = tmp_path / f"victory-{n}"
        d.mkdir()
        (d / "summary.json").write_text("{}", encoding="utf-8")
        os.utime(d / "summary.json", (time.time() - 100 + i * 10,) * 2)
    os.utime(tmp_path / "victory-a" / "summary.json", (time.time(),) * 2)
    assert runs.newest_summary(tmp_path).parent.name == "victory-a"
    assert runs.newest_summary(tmp_path / "none") is None


def test_per_second_csv(pc):
    d = pc.path("runs_dir") / "victory-launch-vi-stable-1127-2310"
    p = runs.find_per_second_csv(d, pc["per_second_csv"])
    assert p and p.name == "per-second.csv"
    fps, free = runs.read_per_second(p, max_points=50)
    assert len(fps) == len(free) <= 50
    assert fps[0] == 17.0 and abs(free[0] - 9.1) < 0.01


def test_per_second_csv_gb_columns(tmp_path):
    p = tmp_path / "per-second.csv"
    p.write_text("second,fps_now,ram_free_gb\n1,20,5.5\n2,21,5.0\n", encoding="utf-8")
    assert runs.read_per_second(p) == ([20.0, 21.0], [5.5, 5.0])
    p.write_text("a,b\n1,2\n", encoding="utf-8")
    assert runs.read_per_second(p) is None


def test_tail_and_current_run(pc):
    lines = runs.tail(pc.path("runner_log"), 3)
    assert len(lines) == 3 and lines[-1].endswith("extra )")
    assert runs.current_run(runs.tail(pc.path("runner_log"), 50)) == "t1census-on-1"
    assert runs.current_run(lines[:-1]) is None
    assert runs.tail(pc.path("runs_dir") / "nope.log", 5) == []


def test_last_pair_results(pc):
    queue = pc.path("queue_file").read_text(encoding="utf-8").splitlines()
    done = ["t1fresh-on-1", "t1fresh-off-1"]
    res = runs.last_pair_results(queue, done, pc.path("runs_dir"))
    assert res["pair"] == "t1fresh"
    arms = {a["name"]: a for a in res["arms"]}
    assert arms["t1fresh-on-1"]["metrics"]["fps_med"] == 14.2
    assert arms["t1fresh-off-1"]["metrics"]["free_low_mib"] == 7305
    assert arms["t1fresh-on-1"]["arm"].startswith("B")


def test_last_pair_follows_renamed_runs(pc):
    rd = pc.path("runs_dir")
    (rd / "victory-t1fresh-on-1-2").mkdir()
    (rd / "victory-t1fresh-on-1-2" / "summary.json").write_text('{"steady": {"fps_med": 99}}', encoding="utf-8")
    queue = pc.path("queue_file").read_text(encoding="utf-8").splitlines()
    res = runs.last_pair_results(queue, ["t1fresh-on-1", "t1fresh-on-1-2", "t1fresh-off-1"], rd)
    arms = {a["name"]: a for a in res["arms"]}
    assert arms["t1fresh-on-1"]["metrics"]["fps_med"] == 99


def test_last_pair_none(pc):
    assert runs.last_pair_results([], [], pc.path("runs_dir")) is None


def test_suite_flags(tmp_path):
    (tmp_path / "suite-wait-gpu").write_text("", encoding="utf-8")
    old = tmp_path / "suite-wait-old"
    old.write_text("", encoding="utf-8")
    os.utime(old, (time.time() - 3 * 3600,) * 2)
    assert runs.suite_flags(tmp_path, 90) == ["suite-wait-gpu"]


def test_pc_busy_text():
    assert runs.pc_busy(True, [], None) == (True, "PC busy: game running")
    assert runs.pc_busy(False, ["suite-wait-gpu"], None) == (True, "PC busy: suite waits for the card (suite-wait-gpu)")
    assert runs.pc_busy(False, [], "t1census-on-1") == (True, "PC busy: runner on t1census-on-1")
    assert runs.pc_busy(False, [], None) == (False, "PC free")
    busy, text = runs.pc_busy(True, ["suite-wait-a"], "x-1")
    assert busy and "game running" in text and "runner on x-1" in text


def test_hardware_parsing():
    assert parse_nvidia_smi("NVIDIA GeForce RTX 3080, 10240\r\n") == ("RTX 3080", 10)
    assert parse_nvidia_smi("") is None
    assert short_cpu("12th Gen Intel(R) Core(TM) i9-12900F") == "i9-12900F"
    assert short_cpu("AMD Ryzen 7 5800X 8-Core Processor") == "Ryzen 7 5800X"
    assert parse_cpu_json('{"Name": "12th Gen Intel(R) Core(TM) i9-12900F", "NumberOfCores": 16}') == ("i9-12900F", 16)
    assert ram_gb_text(34_200_000_000) == "32 GB"
