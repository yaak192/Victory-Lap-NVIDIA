"""PLAY: the refuse-when-running guard, XCL_NETWORK=0 always, and the call to victory-run.ps1."""
import datetime as dt

import pytest

from launch_vi_app import launcher
from launch_vi_app.launcher import GameRunning, clean_env, game_running, parse_launcher_set, parse_tasklist, start_play
from launch_vi_app.model import Selection

TASKLIST = '"System Idle Process","0","Services","0","8 K"\r\n"explorer.exe","4120","Console","1","120,004 K"\r\n"Victory.exe","9912","Console","1","17,000,100 K"\r\n'


def test_parse_tasklist():
    names = parse_tasklist(TASKLIST)
    assert "explorer.exe" in names and "Victory.exe" in names


def test_game_running_guard():
    assert game_running(["explorer.exe", "Victory.exe"], "victory.exe")
    assert not game_running(["explorer.exe", "victory-run.exe", "victoryx.exe"], "victory.exe")
    assert not game_running([], "victory.exe")


class FakePopen:
    calls = []

    def __init__(self, args, **kw):
        FakePopen.calls.append((args, kw))


def test_refuses_when_game_running(catalog, pc):
    FakePopen.calls = []
    sel = Selection(catalog)
    with pytest.raises(GameRunning):
        start_play(sel, pc, processes=["explorer.exe", "victory.exe"], popen=FakePopen)
    assert FakePopen.calls == []


def test_refuses_with_live_process_list(catalog, pc, monkeypatch):
    FakePopen.calls = []
    monkeypatch.setattr(launcher, "list_processes", lambda: ["VICTORY.EXE"])
    with pytest.raises(GameRunning):
        start_play(Selection(catalog), pc, popen=FakePopen)
    assert FakePopen.calls == []


def test_play_calls_victory_run_like_the_launcher(catalog, pc, fix):
    FakePopen.calls = []
    sel = Selection(catalog)
    sel.recommended()
    name, script = start_play(sel, pc, processes=["explorer.exe"], popen=FakePopen,
                              now=dt.datetime(2026, 11, 28, 0, 40))
    assert name == "launch-vi-stable-1128-0040"
    text = script.read_text(encoding="utf-8")
    # The set in the script is the Stable launcher's set (t331 + SB1 since 2026-11-30), read back by the same parser.
    assert parse_launcher_set(text) == parse_launcher_set((fix / "jon-best1130-notwin.ps1").read_text(encoding="latin-1"))
    assert "victory-run.ps1\" -Name $name -Play -Set $Set -Victory " in text
    assert "playbest1130-series-s.cmd" in text
    assert "if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'a game is running' }" in text
    assert "Get-ChildItem env:VICTORY_*" in text
    assert "$env:XCL_NETWORK = '0'" in text
    (args, kw), = FakePopen.calls
    assert args[-1] == str(script) and "-File" in args
    assert kw["env"]["XCL_NETWORK"] == "0"
    assert not any(k.upper().startswith("VICTORY_") for k in kw["env"])


def test_network_is_forced_off_in_env():
    env = clean_env({"PATH": "x", "XCL_NETWORK": "1", "VICTORY_THIN": "0", "xcl_other": "1"})
    assert env["XCL_NETWORK"] == "0"
    assert "VICTORY_THIN" not in env and "xcl_other" not in env
    assert env["PATH"] == "x"


def test_script_quotes_values(catalog, pc):
    from launch_vi_app.launcher import make_play_script
    text = make_play_script("n", ["VICTORY_X=it's"], pc, "C:\\a\\b.cmd")
    assert "'VICTORY_X=it''s'" in text
    assert parse_launcher_set(text) == ["VICTORY_X=it's"]


def test_xcl_cannot_enter_the_script(pc):
    from launch_vi_app.launcher import make_play_script
    text = make_play_script("n", ["VICTORY_A=1", "XCL_NETWORK=1"], pc, "C:\\a\\b.cmd")
    assert "XCL_NETWORK=1" not in text
    assert parse_launcher_set(text) == ["VICTORY_A=1"]


def test_refuses_without_the_play_cmd(catalog, pc):
    FakePopen.calls = []
    sel = Selection(catalog)
    (pc.path("play_launchers_dir") / sel.version.cmd).unlink()  # the play cmd is gone
    with pytest.raises(FileNotFoundError):
        start_play(sel, pc, processes=[], popen=FakePopen)
    assert FakePopen.calls == []
