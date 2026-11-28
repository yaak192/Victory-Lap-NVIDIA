"""TEST BENCH queue lines: the runner format name|launcher|jon-drive|480 or 900|extras,meta."""
import pytest

from launch_vi_app import benchq
from launch_vi_app.benchq import QueueLineError, check_queue_line, format_queue_line, make_pair_lines, parse_line, pending_queue, read_done


def test_sample_lines_are_valid(fix):
    for line in (fix / "auto-queue-sample.txt").read_text(encoding="utf-8").splitlines():
        assert check_queue_line(line) == [], line


def test_format_matches_sample(fix):
    line = format_queue_line("t1fresh-off-1", "jon-t1opt8-notwin.ps1", "jon-drive", 480,
                             ["VICTORY_TABLE_BOUND_FRESH=0"],
                             {"ticket": "259", "arm": "A t1opt8 fresh off (= t1opt3) cafe 8 min", "pair": "t1fresh", "repeat": "1"})
    assert line == (fix / "auto-queue-sample.txt").read_text(encoding="utf-8").splitlines()[1]


def test_no_commas_in_meta():
    with pytest.raises(QueueLineError, match="comma"):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, [], {"arm": "B on, cafe"})


def test_no_bars_or_newlines():
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, [], {"arm": "B on | x"})
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, [], {"arm": "B on\nx"})


def test_seconds_must_be_480_or_900():
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 600, [], {})
    assert format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 900, [], {}) == "a-1|jon-t1opt3-notwin.ps1|jon-drive|900|"


def test_extras_need_values_and_no_network():
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, ["VICTORY_THIN"], {})
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, ["XCL_NETWORK=1"], {})
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, ["VICTORY_LEAVE_OUT=a,b"], {})


def test_ascii_only():
    with pytest.raises(QueueLineError):
        format_queue_line("a-1", "jon-t1opt3-notwin.ps1", "jon-drive", 480, [], {"arm": "B café"})


def test_check_mirrors_runner():
    assert check_queue_line("a|b|c") == ["fewer than 4 fields"]
    assert any("seconds" in w for w in check_queue_line("a|b|c|20|"))
    assert any("no value" in w for w in check_queue_line("a|b|c|480|VICTORY_X"))
    assert any("bad name" in w for w in check_queue_line("a|b|c|480|1X=2"))


def test_parse_line(fix):
    line = (fix / "auto-queue-sample.txt").read_text(encoding="utf-8").splitlines()[1]
    p = parse_line(line)
    assert p["name"] == "t1fresh-off-1" and p["seconds"] == 480
    assert p["settings"] == ["VICTORY_TABLE_BOUND_FRESH=0"]
    assert p["meta"]["pair"] == "t1fresh" and p["meta"]["repeat"] == "1"


def test_read_done_and_pending(pc):
    done = read_done(pc.path("done_file"))
    assert done == ["t1fresh-on-1", "t1fresh-off-1"]
    lines = pc.path("queue_file").read_text(encoding="utf-8").splitlines()
    left = pending_queue(lines + ["# a comment", ""], done)
    assert [parse_line(x)["name"] for x in left] == ["t1census-on-1", "t1dlss-d3-1"]


def test_read_done_missing(tmp_path):
    assert read_done(tmp_path / "nope.txt") == []


def test_pair_lines(catalog):
    bench = catalog.bench_item("Thin Draws")
    on, off = make_pair_lines(bench, 480, "Café (automatic)", [], [])
    assert on == "lvthin-on-1|jon-t1opt3-notwin.ps1|jon-drive|480|ticket=266,arm=B Thin Draws on cafe 8 min,pair=lvthin,repeat=1"
    assert off == "lvthin-off-1|jon-t1opt3-notwin.ps1|jon-drive|480|VICTORY_THIN=0,ticket=266,arm=A Thin Draws off cafe 8 min,pair=lvthin,repeat=1"
    for line in (on, off):
        assert check_queue_line(line) == []


def test_pair_lines_count_up_and_story(catalog):
    bench = catalog.bench_item("Memory Trim 120 s")
    existing = ["lvtrim120-on-1|jon-t1opt3-notwin.ps1|jon-drive|480|VICTORY_MAPPED_TRIM=120,pair=lvtrim120,repeat=1"]
    on, off = make_pair_lines(bench, 900, "Story (you drive)", existing, ["lvtrim120-off-2"])
    assert on.startswith("lvtrim120-on-3|") and off.startswith("lvtrim120-off-3|")
    assert "|900|VICTORY_MAPPED_TRIM=120," in on
    assert "touch=jon" in on and "touch=jon" in off
    assert "story 15 min" in on


def test_coming_bench_cannot_queue(catalog):
    with pytest.raises(QueueLineError, match="coming"):
        make_pair_lines(catalog.bench_item("Texture Preset Balanced"), 480, "Café (automatic)", [], [])


def test_append_lines(tmp_path):
    q = tmp_path / "q.txt"
    q.write_bytes(b"a|b|c|480|")  # no newline at the end
    benchq.append_lines(q, ["x-1|l|jon-drive|480|", "x-2|l|jon-drive|480|"])
    assert q.read_text(encoding="ascii").splitlines() == ["a|b|c|480|", "x-1|l|jon-drive|480|", "x-2|l|jon-drive|480|"]
    benchq.append_lines(tmp_path / "new.txt", ["y-1|l|jon-drive|480|"])
    assert (tmp_path / "new.txt").read_bytes() == b"y-1|l|jon-drive|480|\r\n"
