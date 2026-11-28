"""Small widgets drawn to match mockup v6."""
from __future__ import annotations

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QBrush, QColor, QFontMetrics, QLinearGradient, QPainter, QPainterPath, QPen, QPolygonF, QTextLayout
from PySide6.QtWidgets import QFrame, QGridLayout, QHBoxLayout, QLabel, QPushButton, QSizePolicy, QVBoxLayout, QWidget

from . import theme as T


def label(text: str = "", kind: str = "body", px: float = 14, weight: int = 400, color: str = T.TEXT,
          spacing: float = 0.0, wrap: bool = False, name: str = "") -> QLabel:
    lb = QLabel(text)
    lb.setFont(T.font(kind, px, weight, spacing))
    lb.setStyleSheet(f"color: {color}; background: transparent;")
    lb.setWordWrap(wrap)
    lb.setTextFormat(Qt.PlainText)
    if name:
        lb.setObjectName(name)
    return lb


def h2(text: str) -> QLabel:
    return label(text.upper(), "body", 12, 700, T.ORANGE, 0.16)


def h3(text: str, width: int | None = None) -> QLabel:
    lb = label(text, "display", 20, 700)
    if width:
        elide(lb, text, width)
    return lb


def para(text: str, px: float = 14, color: str = T.DIM) -> QLabel:
    return label(text, "body", px, 400, color, wrap=True)


def mono(text: str, px: float = 11, color: str = T.FAINT, wrap: bool = True) -> QLabel:
    return label(text, "mono", px, 400, color, wrap=wrap)


def elide(lb: QLabel, text: str, width: int):
    fm = QFontMetrics(lb.font())
    short = fm.elidedText(text, Qt.ElideRight, width)
    lb.setText(short)
    if short != text:
        lb.setToolTip(text)
    lb.setMaximumWidth(width)


def badge(kind: str, text: str) -> QLabel:
    c = T.BADGE_COLOURS.get(kind, T.DIM)
    lb = QLabel(text)
    lb.setFont(T.font("mono", 9.5, 600, 0.08))
    lb.setStyleSheet(f"color: {c}; border: 1px solid {c}; padding: 2px 5px; background: transparent;")
    lb.setSizePolicy(QSizePolicy.Fixed, QSizePolicy.Fixed)
    lb.setTextFormat(Qt.PlainText)
    return lb


def button(text: str, accent: bool = False, name: str = "btn") -> QPushButton:
    b = QPushButton(text)
    b.setObjectName(name)
    b.setFont(T.font("body", 13, 600))
    b.setFocusPolicy(Qt.NoFocus)
    b.setCursor(Qt.PointingHandCursor)
    if accent:
        b.setProperty("accent", True)
    return b


def repolish(w: QWidget):
    w.style().unpolish(w)
    w.style().polish(w)
    w.update()


class Clickable(QFrame):
    clicked = Signal()

    def mousePressEvent(self, e):
        if e.button() == Qt.LeftButton:
            self.clicked.emit()
        super().mousePressEvent(e)


class GradientText(QWidget):
    """The LAUNCH VI word mark: orange to pink text."""

    def __init__(self, text: str, px: int = 30):
        super().__init__()
        self.text = text
        self.f = T.font("display", px, 700, 0.05)
        fm = QFontMetrics(self.f)
        self.setFixedSize(fm.horizontalAdvance(text) + 6, fm.height())

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        path = QPainterPath()
        fm = QFontMetrics(self.f)
        path.addText(0, fm.ascent(), self.f, self.text)
        g = QLinearGradient(0, 0, self.width(), 0)
        g.setColorAt(0, QColor(T.ORANGE))
        g.setColorAt(1, QColor(T.PINK))
        p.fillPath(path, QBrush(g))


class ElidedText(QWidget):
    """Wrapped text cut with … when it would run past its box (mockup: overflow hidden)."""

    def __init__(self, text: str, f, color: str, line_h: float = 1.4):
        super().__init__()
        self.text, self.f, self.color, self.lh = text, f, QColor(color), line_h
        self.setProperty("elide", True)
        self.setToolTip(text)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Expanding)
        self.setMinimumHeight(10)

    def paintEvent(self, _):
        p = QPainter(self)
        p.setFont(self.f)
        p.setPen(self.color)
        fm = QFontMetrics(self.f)
        step = fm.height() * self.lh / 1.2
        lay = QTextLayout(self.text, self.f)
        lay.beginLayout()
        y, lines = 0.0, []
        while True:
            ln = lay.createLine()
            if not ln.isValid():
                break
            ln.setLineWidth(self.width())
            lines.append((ln.textStart(), ln.textLength()))
        lay.endLayout()
        max_lines = max(1, int(self.height() // step))
        for i, (s, n) in enumerate(lines[:max_lines]):
            t = self.text[s:s + n].rstrip()
            if i == max_lines - 1 and len(lines) > max_lines:
                t = fm.elidedText(self.text[s:], Qt.ElideRight, self.width())
            p.drawText(QPointF(0, y + fm.ascent()), t)
            y += step


class Picker(QFrame):
    """◀ value ▶"""
    stepped = Signal(int)

    def __init__(self, value: str, can_prev: bool, can_next: bool, changed: bool, enabled_look: bool = True):
        super().__init__()
        self.setObjectName("pick")
        self.setFixedSize(230, 32)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(0)
        self.prev = QPushButton("◀")
        self.next = QPushButton("▶")
        for b, d, ok in ((self.prev, -1, can_prev), (self.next, 1, can_next)):
            b.setObjectName("arrow")
            b.setFixedSize(30, 30)
            b.setFont(T.font("display", 14, 700))
            b.setFocusPolicy(Qt.NoFocus)
            b.setEnabled(ok)
            b.clicked.connect(lambda _=False, d=d: self.stepped.emit(d))
        self.value = label("", "display", 13.5, 600, T.GOLD if changed else T.TEXT, 0.03)
        self.value.setAlignment(Qt.AlignCenter)
        elide(self.value, value, 166)
        self.value.setMinimumWidth(166)
        lay.addWidget(self.prev)
        lay.addWidget(self.value, 1)
        lay.addWidget(self.next)


class Stat(QFrame):
    def __init__(self, big: str, small: str, tone: str = ""):
        super().__init__()
        self.setObjectName("stat")
        lay = QVBoxLayout(self)
        lay.setContentsMargins(10, 8, 10, 8)
        lay.setSpacing(2)
        c = {"ok": T.GREEN, "bad": T.CORAL}.get(tone, T.TEXT)
        self.big = label(big, "display", 18, 700, c)
        self.small = label(small, "body", 11, 400, T.DIM)
        lay.addWidget(self.big)
        lay.addWidget(self.small)


def stats_grid(items) -> QWidget:
    w = QWidget()
    g = QGridLayout(w)
    g.setContentsMargins(0, 0, 0, 0)
    g.setSpacing(6)
    for i, (big, small, tone) in enumerate(items):
        g.addWidget(Stat(big, small, tone), i // 2, i % 2)
    g.setColumnStretch(0, 1)
    g.setColumnStretch(1, 1)
    return w


class Chart(QWidget):
    """fps (gold) and free RAM (sky) with the 20 fps goal and the 4 GB floor."""

    def __init__(self, fps: list[float], free_gb: list[float], width: int = 364, height: int = 120):
        super().__init__()
        self.fps, self.free = fps, free_gb
        self.setFixedSize(width, height)
        self.fmax = max(30.0, max(fps or [0]) * 1.05)
        self.rmax = max(10.0, max(free_gb or [0]) * 1.05)

    def _y(self, v, m):
        h = self.height()
        return h - 6 - v / m * (h - 14)

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.fillRect(self.rect(), QColor(T.INK))
        p.setPen(QPen(QColor(T.LINE), 1))
        p.drawRect(QRectF(0.5, 0.5, self.width() - 1, self.height() - 1))
        w = self.width()
        for val, m, col, dash in ((20, self.fmax, QColor(110, 230, 120, 128), [4, 4]), (4, self.rmax, QColor(255, 80, 110, 128), [2, 4])):
            pen = QPen(col, 1)
            pen.setDashPattern(dash)
            p.setPen(pen)
            y = self._y(val, m)
            p.drawLine(QPointF(0, y), QPointF(w, y))
        for data, m, col in ((self.fps, self.fmax, T.GOLD), (self.free, self.rmax, T.SKY)):
            if len(data) < 2:
                continue
            pts = QPolygonF([QPointF(4 + i * (w - 8) / (len(data) - 1), self._y(v, m)) for i, v in enumerate(data)])
            p.setPen(QPen(QColor(col), 2))
            p.drawPolyline(pts)


def legend() -> QWidget:
    w = QWidget()
    lay = QHBoxLayout(w)
    lay.setContentsMargins(0, 0, 0, 0)
    lay.setSpacing(10)
    for text, c in (("● fps", T.GOLD), ("● free RAM", T.SKY), ("- - 20 fps goal", T.GREEN), ("- - 4 GB floor", T.CORAL)):
        lay.addWidget(label(text, "body", 11, 400, c))
    lay.addStretch(1)
    return w


class StepList(QWidget):
    """An ordered list (queue, build steps). items: (text, note, now)."""

    def __init__(self, items, width: int = 364):
        super().__init__()
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(4)
        for i, (text, note, now) in enumerate(items):
            row = QHBoxLayout()
            row.setSpacing(6)
            num = label(f"{i + 1}.", "body", 12.5, 400, T.TEXT if now else T.DIM)
            num.setFixedWidth(16)
            row.addWidget(num)
            nl = label("", "mono", 11, 400, T.GOLD) if note else None
            note_w = QFontMetrics(nl.font()).horizontalAdvance(note) + 4 if nl else 0
            tl = label("", "body", 12.5, 400, T.TEXT if now else T.DIM)
            elide(tl, text, width - 22 - note_w - 6)
            row.addWidget(tl)
            if nl:
                nl.setText(note)
                row.addWidget(nl)
            row.addStretch(1)
            lay.addLayout(row)
