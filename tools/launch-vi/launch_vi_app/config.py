"""config.json: every path LAUNCH VI uses, in one place."""
from __future__ import annotations

import json
from pathlib import Path

APP_DIR = Path(__file__).resolve().parents[1]


class Config(dict):
    """The config as a dict, with path() for the path keys (relative ones from the app folder)."""

    def __init__(self, data: dict, base: Path):
        super().__init__(data)
        self.base = base

    def path(self, key: str) -> Path:
        p = Path(self[key])
        return p if p.is_absolute() else (self.base / p)

    def fill(self, text: str, **extra) -> str:
        values = {k: v for k, v in self.items() if isinstance(v, str)}
        values.update(extra)
        return text.format(**values)


def load_config(path: Path | str | None = None, overrides: dict | None = None) -> Config:
    path = Path(path) if path else APP_DIR / "config.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    data.pop("_about", None)
    if overrides:
        data.update(overrides)
    return Config(data, path.parent)
