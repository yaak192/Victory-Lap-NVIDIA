"""REPOS: pull folders, git commands, the build hand-off and safe removal."""
import pytest

from launch_vi_app import repos


def test_pull_name():
    assert repos.pull_name("https://github.com/someone/victory", "fix-shadows") == "someone-victory-fix-shadows"
    assert repos.pull_name("https://example.org/a/B.git", "feature/X_1") == "a-b-feature-x-1"
    assert len(repos.pull_name("https://h/" + "x" * 80 + "/y", "z" * 80)) <= 48


@pytest.mark.parametrize("url", ["https://github.com/a/b", "https://example.org/a/b.git", "git@github.com:a/b.git"])
def test_good_urls(url):
    repos.check_url(url)


@pytest.mark.parametrize("url", ["", "-uhttps://x", "file:///C:/src", "C:\\src\\layers", "ext::sh -c x", "https://a b", "http://x/y"])
def test_bad_urls(url):
    with pytest.raises(ValueError):
        repos.check_url(url)


@pytest.mark.parametrize("ref", ["", "-x", "a b", "a..b", "a;b"])
def test_bad_refs(ref):
    with pytest.raises(ValueError):
        repos.check_ref(ref)


def test_git_steps_new_and_existing(pc):
    dest = repos.pull_dir(pc, "someone-victory-fix")
    steps = repos.git_steps(pc, "https://github.com/someone/victory", "fix", dest, exists=False)
    assert steps[0] == ["git", "clone", "--no-checkout", "--", "https://github.com/someone/victory", str(dest)]
    assert steps[1] == ["git", "-C", str(dest), "fetch", "origin", "--", "fix"]
    assert steps[2] == ["git", "-C", str(dest), "checkout", "--detach", "FETCH_HEAD"]
    steps = repos.git_steps(pc, "https://github.com/someone/victory", "fix", dest, exists=True)
    assert steps[0][3:5] == ["remote", "set-url"] and steps[1][3] == "fetch"


def test_pull_dir_stays_in_pulls(pc):
    assert repos.pull_dir(pc, "abc").parent == pc.path("pulls_dir")
    for bad in ("..", "../x", "a/b", "C:\\x", "", "-a"):
        with pytest.raises(ValueError):
            repos.pull_dir(pc, bad)


def test_build_command(pc):
    cmd = repos.build_command(pc, "abc")
    assert cmd[-1] == "abc" and cmd[1].endswith("vm-build.sh") and cmd[0] == "bash"


def test_build_status(pc):
    out = pc.path("vm_out_dir")
    assert repos.build_status(pc, "abc") == "not built"
    (out / "abc").mkdir()
    (out / "abc" / "victory.exe").write_bytes(b"MZ")
    assert repos.build_status(pc, "abc") == "built"
    (out / "abc" / "BUILD-FAILED").write_text("x", encoding="utf-8")
    assert repos.build_status(pc, "abc") == "failed"


def test_remove_only_that_pull(pc):
    pulls = pc.path("pulls_dir")
    (pulls / "keep-me").mkdir()
    (pulls / "keep-me" / "f").write_text("x", encoding="utf-8")
    d = pulls / "gone"
    (d / ".git").mkdir(parents=True)
    ro = d / ".git" / "pack"
    ro.write_text("x", encoding="utf-8")
    ro.chmod(0o444)
    repos.remove_pull(pc, "gone")
    assert not d.exists() and (pulls / "keep-me" / "f").exists()
    with pytest.raises(ValueError):
        repos.remove_pull(pc, "..")


def test_remove_refuses_protected(pc, tmp_path):
    pc["pulls_dir"] = str(tmp_path / "vm-out")
    (tmp_path / "vm-out" / "t1opt3").mkdir(parents=True)
    with pytest.raises(ValueError, match="protected"):
        repos.remove_pull(pc, "t1opt3")
    assert (tmp_path / "vm-out" / "t1opt3").exists()


def test_pulls_registry(pc):
    assert repos.load_pulls(pc) == []
    repos.save_pull(pc, {"name": "a-b-c", "url": "https://github.com/a/b", "ref": "c"})
    repos.save_pull(pc, {"name": "a-b-c", "url": "https://github.com/a/b", "ref": "c", "commit": "1234abcd"})
    assert repos.load_pulls(pc) == [{"name": "a-b-c", "url": "https://github.com/a/b", "ref": "c", "commit": "1234abcd"}]
    repos.forget_pull(pc, "a-b-c")
    assert repos.load_pulls(pc) == []


def test_progress_steps():
    assert repos.progress_step("Compiling victory v0.1.0") == "Build"
    assert repos.progress_step("running 120 tests") == "Tests"
    assert repos.progress_step("copying exe to the PC") == "Copy"
    assert repos.progress_step("hello") is None


def test_run_pull_uses_git_then_build(pc):
    calls = []

    def fake_run(args, log):
        calls.append(args)
        log("ok")
        return 0

    steps = []
    rc = repos.run_pull(pc, "https://github.com/a/b", "main", run=fake_run, on_step=steps.append, log=lambda s: None)
    assert rc == 0
    assert calls[0][1] == "clone" and calls[-1] == repos.build_command(pc, "a-b-main")
    assert steps[0] == "Fetch code" and "Build" in steps
    assert repos.load_pulls(pc)[0]["name"] == "a-b-main"


def test_run_pull_stops_on_git_failure(pc):
    calls = []

    def fake_run(args, log):
        calls.append(args)
        return 128

    rc = repos.run_pull(pc, "https://github.com/a/b", "main", run=fake_run, on_step=lambda s: None, log=lambda s: None)
    assert rc == 128 and len(calls) == 1
