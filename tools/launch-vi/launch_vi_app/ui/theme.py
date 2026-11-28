"""Mockup v6 colours, fonts and the QSS. Square corners everywhere."""
from __future__ import annotations

from pathlib import Path

from PySide6.QtGui import QFont, QFontDatabase

ORANGE, CORAL, PINK, PURPLE, GOLD, GREEN, SKY = "#ff7a3c", "#ff506e", "#f03caa", "#823ce6", "#ffcd46", "#6ee678", "#46aaff"
BG, PANEL, PANEL2, LINE, TEXT, DIM, FAINT = "#0b0616", "#140b22", "#1b1030", "#34204f", "#f4ecff", "#b4a6cc", "#7f7196"
INK = "#0e0819"
BENCH = "#c9a3ff"
BADGE_COLOURS = {"rec": GREEN, "test": GOLD, "new": SKY, "off": CORAL, "bench": BENCH}

FAMILIES = {
    "display": ["Chakra Petch", "Segoe UI", "Arial"],
    "body": ["Inter", "Segoe UI", "Arial"],
    "mono": ["JetBrains Mono", "Consolas", "Courier New"],
}
_loaded = False


def load_fonts():
    """The bundled OFL fonts (fonts/); the fallbacks above when a file is missing."""
    global _loaded
    if _loaded:
        return
    _loaded = True
    d = Path(__file__).resolve().parents[1] / "fonts"
    for f in sorted(d.glob("*.ttf")):
        QFontDatabase.addApplicationFont(str(f))


def font(kind: str, px: float, weight: int = 400, spacing_em: float = 0.0) -> QFont:
    f = QFont()
    f.setFamilies(FAMILIES[kind])
    f.setPixelSize(max(1, round(px)))
    f.setWeight(QFont.Weight(weight))
    if spacing_em:
        f.setLetterSpacing(QFont.AbsoluteSpacing, spacing_em * px)
    f.setHintingPreference(QFont.PreferNoHinting)
    return f


QSS = f"""
* {{ border-radius: 0px; outline: none; }}
QWidget#win {{ background: {BG}; }}
QLabel {{ color: {TEXT}; background: transparent; }}
QToolTip {{ color: {TEXT}; background: {PANEL2}; border: 1px solid {LINE}; padding: 4px; }}

QFrame#head {{ border: 0; border-bottom: 1px solid {LINE};
  background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #23121a, stop:0.5 #1d0a22, stop:1 #170b2b); }}
QLabel#pcbusy {{ color: {GOLD}; border: 1px solid rgba(255,205,70,128); padding: 0px 12px; }}
QLabel#pcfree {{ color: {GREEN}; border: 1px solid rgba(110,230,120,128); padding: 0px 12px; }}

QFrame#tabs {{ background: {PANEL}; border: 0; border-bottom: 1px solid {LINE}; }}
QPushButton#tab {{ color: {DIM}; background: transparent; border: 0; border-right: 1px solid {LINE};
  border-bottom: 3px solid transparent; padding: 0px 22px; }}
QPushButton#tab:hover {{ color: {TEXT}; }}
QPushButton#tab:checked {{ color: {TEXT}; background: {PANEL2}; border-bottom: 3px solid {PINK}; }}

QFrame#main {{ background: {BG}; border: 0; border-right: 1px solid {LINE}; }}
QFrame#side {{ background: {PANEL}; border: 0; }}

QFrame#row {{ background: {PANEL}; border: 1px solid {LINE}; border-left: 3px solid {PANEL}; }}
QFrame#row[current="true"] {{ background: #2e1132; border-left: 3px solid {PINK}; }}
QFrame#pick {{ background: {INK}; border: 1px solid {LINE}; }}
QPushButton#arrow {{ color: {PINK}; background: transparent; border: 0; }}
QPushButton#arrow:disabled {{ color: {FAINT}; }}

QFrame#pages QPushButton {{ color: {DIM}; background: transparent; border: 1px solid {LINE}; padding: 4px 10px; }}
QFrame#pages QPushButton:disabled {{ color: #4a3d5e; border: 1px solid #261838; }}

QFrame#ver, QFrame#pre {{ background: {PANEL}; border: 1px solid {LINE}; }}
QFrame#ver[sel="true"], QFrame#pre[sel="true"] {{ border: 1px solid {ORANGE};
  background: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 #482328, stop:1 #371338); }}

QFrame#stat {{ background: {INK}; border: 1px solid {LINE}; }}

QPushButton#btn {{ color: {TEXT}; background: {PANEL2}; border: 1px solid {LINE}; padding: 10px 16px; }}
QPushButton#btn:hover {{ border: 1px solid {PINK}; }}
QPushButton#btn[accent="true"] {{ border: 1px solid {PINK}; }}
QPushButton#btn:disabled {{ color: {FAINT}; border: 1px solid {LINE}; }}
QPushButton#go {{ color: #ffffff; border: 0;
  background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 {ORANGE}, stop:0.5 {PINK}, stop:1 {PURPLE}); }}
QPushButton#go:hover {{ background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #ff8c55, stop:0.5 #ff55b8, stop:1 #9452f0); }}
QPushButton#go:pressed {{ background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #e86a30, stop:0.5 #d83298, stop:1 #7034cc); }}

QLineEdit#in {{ background: {INK}; border: 1px solid {LINE}; color: {TEXT}; padding: 0px 10px; selection-background-color: {PINK}; }}
QLineEdit#in:focus {{ border: 1px solid {PINK}; }}

QFrame#foot {{ background: {PANEL}; border: 0; border-top: 1px solid {LINE}; }}
"""
