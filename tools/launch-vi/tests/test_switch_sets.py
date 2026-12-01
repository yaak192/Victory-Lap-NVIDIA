"""The switch set for each version and each preset, and the must-hold rule:
Stable + Recommended gives exactly the set of its play launcher (read from it)."""
import json

import pytest

from launch_vi_app.launcher import parse_launcher_set
from launch_vi_app.model import Selection, build_switch_set, load_catalog


def t1opt3(fix):
    """The set of the Stable build's play launcher (jon-best1130-notwin.ps1 since 2026-11-30 18:30; the name is kept for the tests below)."""
    return parse_launcher_set((fix / "jon-best1130-notwin.ps1").read_text(encoding="latin-1"))


def previous_set(fix):
    return parse_launcher_set((fix / "jon-tonight-t306.ps1").read_text(encoding="latin-1"))


def test_parse_launcher_set_reads_the_whole_block(fix):
    s = t1opt3(fix)
    assert "VICTORY_SETTINGS_MENU=1" in s
    assert "VICTORY_UPSCALER=6" in s and "VICTORY_BVH_LOG_ONCE=1" in s and "VICTORY_TEXTURE_DROP_MIPS=0" in s
    assert all(x.startswith("VICTORY_") for x in s)


def test_at_most_three_builds(catalog):
    assert 1 <= len(catalog.versions) <= 3


def test_stable_recommended_equals_its_launcher(catalog, fix):
    sel = Selection(catalog)
    sel.recommended()
    assert sel.version_id == "stable"
    assert sel.switch_set() == t1opt3(fix)


def test_stable_reset_equals_its_launcher(catalog, fix):
    sel = Selection(catalog)
    sel.step("cap", +1)
    sel.reset()
    assert sel.switch_set() == t1opt3(fix)


def test_previous_recommended_equals_its_launcher(catalog, fix):
    sel = Selection(catalog)
    sel.recommended()
    sel.set_version("previous")
    assert sel.switch_set() == previous_set(fix)


def test_census_row_adds_census(catalog, fix):
    sel = Selection(catalog)
    sel.step("census", +1)
    assert sel.switch_set() == t1opt3(fix) + ["VICTORY_MEMORY_CENSUS=1"]
    sel.step("census", -1)
    assert sel.switch_set() == t1opt3(fix)


def test_hud_row_only_on_previous(catalog):
    # The HUD is built into t306 (Previous) only, since 2026-11-30.
    assert "VICTORY_HUD=1" not in build_switch_set(catalog, "stable", {"hud": "On"})
    assert "VICTORY_HUD=1" not in build_switch_set(catalog, "previous", {"hud": "Off"})


def test_locked_rows_do_not_apply(catalog):
    # Texture Freshness: its switch is not in these builds, so the row is locked and never written.
    vals = {"freshtex": "On"}
    assert "VICTORY_TABLE_BOUND_FRESH=1" not in build_switch_set(catalog, "stable", vals)


def test_rejected_rows_never_apply(catalog):
    for vid in ("stable", "previous"):
        s = build_switch_set(catalog, vid, {"bar": "On", "floortrim": "On"})
        assert not any(x.startswith("VICTORY_WINDOWS_BAR_MB") for x in s)
        assert not any(x.startswith("VICTORY_MAPPED_TRIM_FLOOR") for x in s)
    sel = Selection(catalog)
    before = sel.values["bar"]
    sel.step("bar", +1)
    assert sel.values["bar"] == before


def test_upscaler_dlss_swaps_switches(catalog):
    sel = Selection(catalog)
    sel.step("upscaler", +1)
    s = sel.switch_set()
    assert "VICTORY_DLSS=1" in s
    assert not any(x.startswith("VICTORY_UPSCALER=") for x in s)
    assert "VICTORY_DLSS_MODE=quality" in s
    assert not any(x.startswith("VICTORY_FRAMEGEN") for x in s)
    sel.step("framegen", +1)
    assert "VICTORY_FRAMEGEN=2" in sel.switch_set()


def test_dlss_rows_need_dlss(catalog):
    s = build_switch_set(catalog, "stable", {"dlssmode": "DLAA", "framegen": "4×"})
    assert not any(x.startswith("VICTORY_DLSS_MODE") or x.startswith("VICTORY_FRAMEGEN") for x in s)


def test_cap_and_overlay(catalog):
    s = build_switch_set(catalog, "stable", {"cap": "30", "overlay": "Full"})
    assert "VICTORY_FRAME_INTERVAL_US=33333" in s
    assert "VICTORY_PANEL=2" in s and "VICTORY_PANEL=1" not in s
    s = build_switch_set(catalog, "stable", {"overlay": "Off"})
    assert not any(x.startswith("VICTORY_PANEL") for x in s)


def test_memory_optimizations_off_removes_all_13(catalog, fix):
    s = build_switch_set(catalog, "stable", {"ourfixes": "Off"})
    base = t1opt3(fix)
    removed = [x for x in base if x not in s]
    assert len(removed) == 13
    assert "VICTORY_MAPPED_TRIM=30" in removed  # the trim row needs the fixes on
    assert all(x in base for x in s)


def test_trim_interval(catalog):
    s = build_switch_set(catalog, "stable", {"trim": "120 s"})
    assert "VICTORY_MAPPED_TRIM=120" in s and "VICTORY_MAPPED_TRIM=30" not in s
    # Changed in place: the order of the set stays the launcher's.
    assert build_switch_set(catalog, "stable", {}).index("VICTORY_MAPPED_TRIM=30") == s.index("VICTORY_MAPPED_TRIM=120")


@pytest.mark.parametrize("preset", ["Low", "Medium", "Balanced", "High", "Custom"])
def test_presets_are_stored_but_coming(catalog, fix, preset):
    sel = Selection(catalog)
    sel.apply_preset(preset)
    assert sel.preset == preset
    # Until the texture switches land (presets_coming), every preset gives the plain Stable set.
    assert sel.switch_set() == t1opt3(fix)
    assert not any("TEXTURE_QUALITY" in x for x in sel.switch_set())


@pytest.mark.parametrize("preset,expect", [
    ("Low", {"WORLD": "low", "FAR": "low", "PLANTS": "low"}),
    ("Medium", {"WORLD": "medium", "FAR": "low", "PLANTS": "medium"}),
    ("Balanced", {"WORLD": "high", "FAR": "medium", "PLANTS": "medium"}),
    ("High", {"WORLD": "high", "FAR": "high", "PLANTS": "high"}),
])
def test_presets_write_their_switches_once_landed(tmp_path, preset, expect):
    from conftest import ROOT, FIX
    st = json.loads((ROOT / "settings.json").read_text(encoding="utf-8"))
    st["presets_coming"] = False
    for s in st["settings"]:
        if s["id"] in ("world", "far", "plants"):
            s["coming"] = False
    p = tmp_path / "settings.json"
    p.write_text(json.dumps(st), encoding="utf-8")
    cat = load_catalog(ROOT / "versions.json", p, FIX)
    sel = Selection(cat)
    sel.apply_preset(preset)
    s = sel.switch_set()
    for k, v in expect.items():
        assert f"VICTORY_TEXTURE_QUALITY_{k}={v}" in s


def test_preset_rows_and_custom(catalog):
    sel = Selection(catalog)
    sel.apply_preset("Balanced")
    assert (sel.values["world"], sel.values["far"], sel.values["plants"]) == ("High", "Medium", "Medium")
    sel.step("plants", +1)  # a single row change makes it Custom
    assert sel.preset == "Custom"
    sel.step("plants", -1)
    assert sel.preset == "Balanced"


def test_recommended_and_reset_presets(catalog):
    sel = Selection(catalog)
    assert sel.preset == "High"
    sel.recommended()
    assert sel.preset == "Balanced"
    sel.reset()
    assert sel.preset == "High"


def test_version_change_keeps_preset(catalog):
    sel = Selection(catalog)
    sel.apply_preset("Low")
    sel.set_version("previous")
    assert sel.preset == "Low" and sel.values["world"] == "Low"


def test_network_switches_never_pass(catalog, tmp_path):
    from conftest import ROOT, FIX
    st = json.loads((ROOT / "settings.json").read_text(encoding="utf-8"))
    st["settings"][4]["values"][1]["set"] = {"XCL_NETWORK": "1", "VICTORY_FRAME_INTERVAL_US": "33333"}
    p = tmp_path / "settings.json"
    p.write_text(json.dumps(st), encoding="utf-8")
    cat = load_catalog(ROOT / "versions.json", p, FIX)
    s = build_switch_set(cat, "stable", {"cap": "30"})
    assert not any(x.upper().startswith("XCL_") for x in s)
    assert "VICTORY_FRAME_INTERVAL_US=33333" in s


def test_summary_line(catalog):
    sel = Selection(catalog)
    sel.step("cap", +1)
    text = sel.summary_text()
    assert text.startswith("Stable · Textures High")
    assert "Frame Rate Cap: 30" in text
