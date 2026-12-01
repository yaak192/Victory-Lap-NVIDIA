"""Versions, settings and presets, and the switch set a choice gives."""
from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path

STATUS_BADGES = {
    "proven": ("rec", "PROVEN"),
    "testing": ("test", "TESTING"),
    "new": ("new", "NEW"),
    "rejected": ("off", "REJECTED"),
}


def is_game_switch(key: str) -> bool:
    """Only VICTORY_* switches go to the game. XCL_* (the network) never does."""
    return key.upper().startswith("VICTORY_") and not key.upper().startswith("XCL_")


@dataclass
class Value:
    label: str
    set: dict = field(default_factory=dict)
    unset: list = field(default_factory=list)


@dataclass
class Setting:
    id: str
    tab: str
    name: str
    values: list
    recommended: str
    status: str = "proven"
    tech: str = ""
    detail: str = ""
    tested: str = ""
    versions: list | None = None
    needs: dict | None = None
    rejected: bool = False
    coming: bool = False
    bench: bool = False
    sub: bool = False

    @property
    def labels(self) -> list[str]:
        return [v.label for v in self.values]

    def value(self, label: str) -> Value:
        for v in self.values:
            if v.label == label:
                return v
        return self.value(self.recommended)

    def unlocked(self, version_id: str) -> bool:
        if self.rejected:
            return False
        return self.versions is None or version_id in self.versions

    def needs_met(self, values: dict) -> bool:
        if not self.needs:
            return True
        return all(values.get(k) == v for k, v in self.needs.items())

    def switches_text(self, label: str) -> str:
        v = self.value(label)
        parts = [f"{k}={x}" for k, x in v.set.items()] + [f"{k} out" for k in v.unset]
        return " · ".join(parts)


@dataclass
class Version:
    id: str
    name: str
    badge: str
    badge_kind: str
    build: str
    detail: str
    meta: str
    cmd: str
    launcher: str
    defaults: dict
    base_set: list


class Catalog:
    def __init__(self, versions: list[Version], settings: list[Setting], presets: list[dict],
                 bench: list[dict], tabs: list[str], presets_coming: bool, preset_default: str, preset_recommended: str):
        self.versions = versions
        self.settings = settings
        self.presets = presets
        self.bench = bench
        self.tabs = tabs
        self.presets_coming = presets_coming
        self.preset_default = preset_default
        self.preset_recommended = preset_recommended
        self._s = {s.id: s for s in settings}
        self._v = {v.id: v for v in versions}

    def setting(self, sid: str) -> Setting:
        return self._s[sid]

    def version(self, vid: str) -> Version:
        return self._v[vid]

    def tab_settings(self, tab: str) -> list[Setting]:
        return [s for s in self.settings if s.tab == tab]

    def preset(self, pid: str) -> dict:
        for p in self.presets:
            if p["id"] == pid:
                return p
        raise KeyError(pid)

    def bench_item(self, label: str) -> dict:
        for b in self.bench:
            if b["label"] == label:
                return b
        raise KeyError(label)


def load_catalog(versions_path: Path | str, settings_path: Path | str, launchers_dir: Path | str | None = None) -> Catalog:
    vdata = json.loads(Path(versions_path).read_text(encoding="utf-8"))
    sdata = json.loads(Path(settings_path).read_text(encoding="utf-8"))
    raw = {v["id"]: v for v in vdata["versions"]}

    def base_of(v):
        # Jon 22:20 2026-11-28: LAUNCH VI started a stale copy of his set (no menu, no BVH fix, dropped textures).
        # A version names its play launcher and the set is read from it at every start, so the two never drift.
        if "base_from_launcher" in v:
            from .launcher import parse_launcher_set
            if launchers_dir is None:
                raise ValueError(f"version {v['id']} reads its set from a launcher: launchers_dir is needed")
            text = (Path(launchers_dir) / v["base_from_launcher"]).read_text(encoding="latin-1")
            return parse_launcher_set(text)
        if "base_set" in v:
            return list(v["base_set"])
        return base_of(raw[v["base_from"]]) + list(v.get("base_add", []))

    versions = [Version(id=v["id"], name=v["name"], badge=v["badge"], badge_kind=v["badge_kind"], build=v["build"],
                        detail=v["detail"], meta=v["meta"], cmd=v["cmd"], launcher=v.get("launcher", ""),
                        defaults=dict(v.get("defaults", {})), base_set=base_of(v))
                for v in vdata["versions"]]
    settings = []
    for s in sdata["settings"]:
        vals = [Value(label=x["label"], set=dict(x.get("set", {})), unset=list(x.get("unset", []))) for x in s["values"]]
        settings.append(Setting(id=s["id"], tab=s["tab"], name=s["name"], values=vals, recommended=s["recommended"],
                                status=s.get("status", "proven"), tech=s.get("tech", ""), detail=s.get("detail", ""),
                                tested=s.get("tested", ""), versions=s.get("versions"), needs=s.get("needs"),
                                rejected=bool(s.get("rejected")), coming=bool(s.get("coming")), bench=bool(s.get("bench")),
                                sub=bool(s.get("sub"))))
    return Catalog(versions, settings, sdata["presets"], sdata.get("bench", []), sdata["tabs"],
                   bool(sdata.get("presets_coming")), sdata.get("preset_default", "High"),
                   sdata.get("preset_recommended", "Balanced"))


def build_switch_set(catalog: Catalog, version_id: str, values: dict) -> list[str]:
    """The version's base set, then each unlocked row's value in file order.
    A set switch is changed in place (or added at the end); an unset one is taken out."""
    version = catalog.version(version_id)
    items: dict[str, str] = {}
    for pair in version.base_set:
        k, _, v = pair.partition("=")
        items[k] = v
    effective = {s.id: values.get(s.id, version.defaults.get(s.id, s.recommended)) for s in catalog.settings}
    for s in catalog.settings:
        if s.bench or s.coming or not s.unlocked(version_id) or not s.needs_met(effective):
            continue
        val = s.value(effective[s.id])
        for k in val.unset:
            items.pop(k, None)
        for k, v in val.set.items():
            items[k] = str(v)
    return [f"{k}={v}" for k, v in items.items() if is_game_switch(k)]


class Selection:
    """What Jon has picked: a version, a texture preset and a value for every row."""

    def __init__(self, catalog: Catalog, version_id: str = "stable", preset: str | None = None):
        self.catalog = catalog
        self.version_id = version_id
        self.preset = preset or catalog.preset_default
        self.values: dict[str, str] = {}
        self._apply_version()

    @property
    def version(self) -> Version:
        return self.catalog.version(self.version_id)

    def _apply_version(self):
        bench = {s.id: self.values[s.id] for s in self.catalog.settings if s.bench and s.id in self.values}
        self.values = {s.id: s.recommended for s in self.catalog.settings}
        self.values.update(self.version.defaults)
        self.values.update(bench)
        self._apply_preset_rows()

    def _apply_preset_rows(self):
        p = self.catalog.preset(self.preset)
        if p.get("set"):
            self.values.update(p["set"])

    def set_version(self, vid: str):
        self.version_id = vid
        self._apply_version()

    def apply_preset(self, pid: str):
        self.preset = pid
        self._apply_preset_rows()

    def match_preset(self):
        for p in self.catalog.presets:
            if p.get("set") and all(self.values.get(k) == v for k, v in p["set"].items()):
                self.preset = p["id"]
                return
        self.preset = "Custom"

    def reset(self):
        self.preset = self.catalog.preset_default
        self._apply_version()

    def recommended(self):
        self.version_id = "stable"
        self.preset = self.catalog.preset_recommended
        self._apply_version()

    def can_change(self, sid: str) -> bool:
        s = self.catalog.setting(sid)
        return s.bench or (s.unlocked(self.version_id) and len(s.values) > 1)

    def step(self, sid: str, d: int) -> bool:
        s = self.catalog.setting(sid)
        if not self.can_change(sid):
            return False
        labels = s.labels
        i = labels.index(self.values[sid]) if self.values[sid] in labels else 0
        j = max(0, min(len(labels) - 1, i + d))
        if j == i:
            return False
        self.values[sid] = labels[j]
        if sid in self._preset_rows():
            self.match_preset()
        return True

    def _preset_rows(self) -> set:
        rows = set()
        for p in self.catalog.presets:
            rows.update((p.get("set") or {}).keys())
        return rows

    def switch_set(self) -> list[str]:
        return build_switch_set(self.catalog, self.version_id, self.values)

    def changed(self) -> list[Setting]:
        rows = self._preset_rows()
        out = []
        for s in self.catalog.settings:
            default = self.version.defaults.get(s.id, s.recommended)
            if s.bench or s.id in rows or not s.unlocked(self.version_id):
                continue
            if self.values.get(s.id) != default:
                out.append(s)
        return out

    def summary_text(self) -> str:
        parts = [self.version.name, f"Textures {self.preset}"]
        parts += [f"{s.name}: {self.values[s.id]}" for s in self.changed()]
        return " · ".join(parts)

    def to_state(self) -> dict:
        return {"version": self.version_id, "preset": self.preset, "values": dict(self.values)}

    def load_state(self, state: dict):
        try:
            if state.get("version") in {v.id for v in self.catalog.versions}:
                self.version_id = state["version"]
            if state.get("preset") in {p["id"] for p in self.catalog.presets}:
                self.preset = state["preset"]
            self._apply_version()
            for k, v in (state.get("values") or {}).items():
                try:
                    s = self.catalog.setting(k)
                except KeyError:
                    continue
                if v in s.labels and (s.bench or s.unlocked(self.version_id)):
                    self.values[k] = v
        except Exception:
            self.reset()
