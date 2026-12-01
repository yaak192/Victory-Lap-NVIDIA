"""The LAUNCH VI window: one fixed 1280x760 window, seven tabs, nothing scrolls."""
from __future__ import annotations

import concurrent.futures as cf
import json
import threading
import time

from PySide6.QtCore import QEvent, QObject, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QIcon, QLinearGradient, QPainter, QPixmap
from PySide6.QtWidgets import (QApplication, QFrame, QGraphicsOpacityEffect, QGridLayout, QHBoxLayout, QLabel,
                               QLineEdit, QPushButton, QSizePolicy, QVBoxLayout, QWidget)

from .. import benchq, repos, runs
from ..launcher import GameRunning, game_running, list_processes, start_play
from ..model import STATUS_BADGES, Selection
from . import theme as T
from .widgets import (Chart, Clickable, ElidedText, GradientText, Picker, StepList, badge, button, elide, h2, h3,
                      label, legend, mono, para, repolish, stats_grid)

WINDOW_W, WINDOW_H = 1280, 760
TITLE_H = 34                      # Windows draws the title bar (mockup: 34 px)
CLIENT_H = WINDOW_H - TITLE_H     # 726: header 64, tabs 44, body, bottom bar 92
TABS = ["Play", "Graphics", "System", "Test Bench", "Repos"]  # Jon 22:30 11-28: fewer, bigger tabs (Graphics = upscaling + textures; System = memory + display)
PER_PAGE = 7
REPOS_PER_PAGE = 5
SIDE_W = 400
SIDE_IN = SIDE_W - 36


def page_rows(rows: list, page: int, per: int = PER_PAGE):
    pages = max(1, -(-len(rows) // per))
    page = max(0, min(page, pages - 1))
    return rows[page * per:(page + 1) * per], pages


def clear(layout):
    while layout.count():
        it = layout.takeAt(0)
        w = it.widget()
        if w is not None:
            w.hide()
            w.setParent(None)
            w.deleteLater()
        elif it.layout() is not None:
            clear(it.layout())


def fmt(v, unit: str = "", nd: int = 1) -> str:
    if v is None:
        return "—"
    if isinstance(v, float):
        v = round(v, nd)
        if v == int(v) and nd == 0:
            v = int(v)
    return f"{v}{unit}"


class Bridge(QObject):
    status = Signal(dict)
    hardware = Signal(dict)
    pull_step = Signal(str)
    pull_line = Signal(str)
    pull_done = Signal(int)


class RowWidget(Clickable):
    def __init__(self, s, sel: Selection, focus: bool):
        super().__init__()
        self.setObjectName("row")
        self.setFixedHeight(46)
        self.sid = s.id
        unlocked = s.bench or s.unlocked(sel.version_id)
        self.setProperty("current", focus)
        self.setProperty("locked", not unlocked)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(10, 0, 12, 0)
        lay.setSpacing(8)
        name = label(s.name, "body", 14, 500, T.DIM if s.sub else T.TEXT)
        lay.addWidget(name)
        kind, text = STATUS_BADGES.get(s.status, ("rec", "PROVEN"))
        if s.coming and s.status != "rejected":
            kind, text = "test", "COMING"
        self.badge = badge(kind, text)
        self.badge.setVisible(s.status != "proven" or s.coming)
        lay.addWidget(self.badge)
        lay.addStretch(1)
        val = sel.values.get(s.id, s.recommended)
        labels = s.labels
        i = labels.index(val) if val in labels else 0
        default = sel.version.defaults.get(s.id, s.recommended)
        shown = val if unlocked or s.rejected else "Locked"
        self.picker = Picker(shown, unlocked and i > 0, unlocked and i < len(labels) - 1, unlocked and val != default)
        lay.addWidget(self.picker)
        if not unlocked:
            eff = QGraphicsOpacityEffect(self)
            eff.setOpacity(0.5)
            self.setGraphicsEffect(eff)


class MainWindow(QWidget):
    def __init__(self, cfg, catalog, hardware: dict | None = None, poll: bool = True, processes=None, popen=None):
        super().__init__()
        T.load_fonts()
        self.cfg, self.cat = cfg, catalog
        self.sel = Selection(catalog)
        self._load_state()
        self.processes = processes or list_processes
        self.popen = popen
        self.current_tab = "Play"
        self.focus_id: str | None = None
        self.page = 0
        self.repo_focus: str | None = None
        self.repo_url, self.repo_ref = "", ""
        self.pull = {"name": None, "ref": "", "steps": {}, "lines": [], "running": False, "queue": []}
        self.st = {"game": False, "busy": (False, "PC free"), "queue": [], "current": None, "tail": [],
                   "pair": None, "session": None, "chart": None, "builds": {}}
        self.hw = hardware or {"gpu": "…", "cpu": "…", "ram": "…"}
        self.bridge = Bridge()
        self.bridge.status.connect(self._apply_status)
        self.bridge.hardware.connect(self._apply_hardware)
        self.bridge.pull_step.connect(self._pull_step)
        self.bridge.pull_line.connect(self._pull_line)
        self.bridge.pull_done.connect(self._pull_done)
        self._pool = cf.ThreadPoolExecutor(max_workers=2)
        self._status_busy = False
        self._status_msg_until = 0.0
        self._rows = {}

        self.setObjectName("win")
        self.setWindowTitle("LAUNCH VI")
        self.setWindowIcon(self._icon())
        self.setFixedSize(WINDOW_W, CLIENT_H)
        self.setAttribute(Qt.WA_StyledBackground, True)
        self.setStyleSheet(T.QSS)
        self.setFocusPolicy(Qt.StrongFocus)
        self.timer = QTimer(self)
        self.timer.timeout.connect(self._poll)
        self.msg_timer = QTimer(self)
        self.msg_timer.setSingleShot(True)
        self.msg_timer.timeout.connect(self._clear_status)
        self._build()
        self.render()
        QApplication.instance().installEventFilter(self)
        if hardware is None:
            threading.Thread(target=self._detect_hw, daemon=True).start()
        if poll:
            self._poll()
            self.timer.start(int(cfg.get("poll_seconds", 5)) * 1000)

    # ---------- frame ----------
    def _icon(self) -> QIcon:
        pm = QPixmap(32, 32)
        p = QPainter(pm)
        g = QLinearGradient(0, 0, 32, 32)
        g.setColorAt(0, QColor(T.ORANGE))
        g.setColorAt(1, QColor(T.PINK))
        p.fillRect(pm.rect(), g)
        p.end()
        return QIcon(pm)

    def _build(self):
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)
        # header
        head = QFrame(objectName="head")
        head.setFixedHeight(64)
        hl = QHBoxLayout(head)
        hl.setContentsMargins(20, 0, 20, 0)
        hl.setSpacing(22)
        hl.addWidget(GradientText("LAUNCH VI", 30))
        self.hw_box = QHBoxLayout()
        self.hw_box.setSpacing(16)
        hl.addLayout(self.hw_box)
        hl.addStretch(1)
        self.pc = QLabel()
        self.pc.setFont(T.font("body", 12.5, 600))
        self.pc.setFixedHeight(32)
        self.pc.setTextFormat(Qt.PlainText)
        hl.addWidget(self.pc)
        root.addWidget(head)
        self._render_hw()
        # tabs
        tabs = QFrame(objectName="tabs")
        tabs.setFixedHeight(44)
        tl = QHBoxLayout(tabs)
        tl.setContentsMargins(0, 0, 0, 0)
        tl.setSpacing(0)
        self.tab_buttons = {}
        for t in TABS:
            b = QPushButton(t.upper(), objectName="tab")
            b.setCheckable(True)
            b.setFont(T.font("display", 14, 600, 0.08))
            b.setFocusPolicy(Qt.NoFocus)
            b.setCursor(Qt.PointingHandCursor)
            b.setFixedHeight(43)
            b.clicked.connect(lambda _=False, t=t: self.show_tab(t))
            tl.addWidget(b)
            self.tab_buttons[t] = b
        tl.addStretch(1)
        hint = label("◀ ▶ change · ↑ ↓ move · Tab next tab", "mono", 11.5, 400, T.FAINT)
        hint.setContentsMargins(0, 0, 16, 0)
        tl.addWidget(hint)
        root.addWidget(tabs)
        # body
        body = QHBoxLayout()
        body.setContentsMargins(0, 0, 0, 0)
        body.setSpacing(0)
        self.main = QFrame(objectName="main")
        self.main_l = QVBoxLayout(self.main)
        self.main_l.setContentsMargins(20, 16, 21, 16)
        self.main_l.setSpacing(10)
        self.side = QFrame(objectName="side")
        self.side.setFixedWidth(SIDE_W)
        self.side_l = QVBoxLayout(self.side)
        self.side_l.setContentsMargins(18, 16, 18, 16)
        self.side_l.setSpacing(10)
        body.addWidget(self.main, 1)
        body.addWidget(self.side)
        root.addLayout(body, 1)
        # bottom bar
        foot = QFrame(objectName="foot")
        foot.setFixedHeight(92)
        fl = QHBoxLayout(foot)
        fl.setContentsMargins(20, 0, 20, 0)
        fl.setSpacing(16)
        left = QVBoxLayout()
        left.setSpacing(6)
        left.addStretch(1)
        facts = QHBoxLayout()
        facts.setSpacing(18)
        for k, v in (("Network", "Blocked"), ("Logging", "Light"), ("Saves", "Copy"), ("Profile", "Series S")):
            lb = QLabel(f"<span style='color:{T.DIM}'>{k}</span> <b style='color:{T.TEXT}'>{v}</b>")
            lb.setFont(T.font("body", 12.5))
            facts.addWidget(lb)
        facts.addStretch(1)
        left.addLayout(facts)
        self.summary = QLabel()
        self.summary.setFont(T.font("body", 13))
        self.summary.setFixedWidth(720)
        left.addWidget(self.summary)
        left.addStretch(1)
        fl.addLayout(left, 1)
        self.rec_btn = button("Recommended")
        self.rec_btn.clicked.connect(self.recommended)
        self.reset_btn = button("Reset")
        self.reset_btn.clicked.connect(self.reset)
        fl.addWidget(self.rec_btn)
        fl.addWidget(self.reset_btn)
        self.go = QPushButton("PLAY", objectName="go")
        self.go.setFixedSize(220, 58)
        self.go.setFont(T.font("display", 22, 700, 0.16))
        self.go.setFocusPolicy(Qt.NoFocus)
        self.go.setCursor(Qt.PointingHandCursor)
        self.go.clicked.connect(self.play)
        fl.addWidget(self.go)
        root.addWidget(foot)

    def _render_hw(self):
        clear(self.hw_box)
        for k in ("gpu", "cpu", "ram"):
            box = QHBoxLayout()
            box.setSpacing(4)
            box.addWidget(label(k.upper(), "body", 11, 600, T.ORANGE, 0.12))
            v = label("", "body", 12.5, 400, T.DIM)
            elide(v, self.hw.get(k, "—"), 200)
            box.addWidget(v)
            self.hw_box.addLayout(box)

    # ---------- state ----------
    def _load_state(self):
        try:
            self.sel.load_state(json.loads(self.cfg.path("state_file").read_text(encoding="utf-8")))
        except (OSError, ValueError):
            pass

    def _save_state(self):
        try:
            p = self.cfg.path("state_file")
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(json.dumps(self.sel.to_state(), indent=1), encoding="utf-8")
        except OSError:
            pass

    def changed(self):
        self._save_state()
        self.render()

    # ---------- render ----------
    def render(self):
        for t, b in self.tab_buttons.items():
            b.setChecked(t == self.current_tab)
        clear(self.main_l)
        clear(self.side_l)
        if self.current_tab == "Play":
            self._render_play()
            self._render_session()
        elif self.current_tab == "Repos":
            self._render_repos()
            self._render_repo_side()
        else:
            self._render_list()
            if self.current_tab == "Test Bench":
                self._render_bench()
            else:
                self._render_info()
        self._render_summary()
        self._render_pc()

    def _render_side_only(self):
        clear(self.side_l)
        if self.current_tab == "Play":
            self._render_session()
        elif self.current_tab == "Repos":
            self._render_repo_side()
        elif self.current_tab == "Test Bench":
            self._render_bench()
        else:
            self._render_info()

    def _render_pc(self):
        busy, text = self.st["busy"]
        self.pc.setObjectName("pcbusy" if busy else "pcfree")
        fm = self.pc.fontMetrics()
        self.pc.setText(fm.elidedText("● " + text, Qt.ElideRight, 380))
        self.pc.setToolTip(text)
        repolish(self.pc)

    def _render_summary(self):
        if time.time() < self._status_msg_until:
            return
        sel = self.sel
        items = [f"<b style='color:{T.GOLD}'>{sel.version.name}</b>", f"Textures <b style='color:{T.GOLD}'>{sel.preset}</b>"]
        plain = [sel.version.name, f"Textures {sel.preset}"]
        fm = self.summary.fontMetrics()
        changed = sel.changed()
        for i, s in enumerate(changed):
            more = len(changed) - i - 1
            add = f"{s.name}: {sel.values[s.id]}"
            tail = f" · +{more} more" if more else ""
            if fm.horizontalAdvance(" · ".join(plain + [add]) + tail) > self.summary.width() - 10:
                items.append(f"+{len(changed) - i} more")
                break
            plain.append(add)
            items.append(f"{s.name}: <b style='color:{T.GOLD}'>{sel.values[s.id]}</b>")
        self.summary.setStyleSheet(f"color: {T.TEXT};")
        self.summary.setText(" · ".join(items))

    def say(self, text: str, bad: bool = False, seconds: float = 8):
        self._status_msg_until = time.time() + seconds
        self.summary.setStyleSheet(f"color: {T.CORAL if bad else T.GREEN};")
        fm = self.summary.fontMetrics()
        self.summary.setText(fm.elidedText(text, Qt.ElideRight, self.summary.width() - 10).replace("<", "&lt;"))
        self.summary.setToolTip(text)
        self._last_status = text
        self.msg_timer.start(int(seconds * 1000))

    def status_text(self) -> str:
        return getattr(self, "_last_status", "")

    def _clear_status(self):
        self._status_msg_until = 0
        self._render_summary()

    # ----- play tab -----
    def _render_play(self):
        L = self.main_l
        L.addWidget(h2("Version"))
        grid = QGridLayout()
        grid.setSpacing(8)
        for i, v in enumerate(self.cat.versions):
            card = Clickable(objectName="ver")
            card.setProperty("sel", v.id == self.sel.version_id)
            card.setFixedHeight(204)
            card.setCursor(Qt.PointingHandCursor)
            cl = QVBoxLayout(card)
            cl.setContentsMargins(12, 12, 12, 12)
            cl.setSpacing(6)
            n = label(v.name, "display", 15, 700, wrap=True)
            cl.addWidget(n)
            cl.addWidget(badge(v.badge_kind, v.badge), 0, Qt.AlignLeft)
            cl.addWidget(ElidedText(v.detail, T.font("body", 12), T.DIM), 1)
            cl.addWidget(ElidedText(v.meta, T.font("mono", 10.5), T.FAINT), 0)
            card.layout().itemAt(3).widget().setFixedHeight(34)
            card.clicked.connect(lambda v=v: self.pick_version(v.id))
            card.setToolTip(f"{v.name}\n{v.detail}\n{v.meta}")
            grid.addWidget(card, 0, i)
            grid.setColumnStretch(i, 1)
        L.addLayout(grid)
        row = QHBoxLayout()
        row.setSpacing(8)
        row.addWidget(h2("Texture preset"))
        if self.cat.presets_coming:
            row.addWidget(badge("test", "COMING"))
        row.addStretch(1)
        L.addSpacing(8)
        L.addLayout(row)
        pg = QGridLayout()
        pg.setSpacing(8)
        for i, p in enumerate(self.cat.presets):
            card = Clickable(objectName="pre")
            card.setProperty("sel", p["id"] == self.sel.preset)
            card.setCursor(Qt.PointingHandCursor)
            cl = QVBoxLayout(card)
            cl.setContentsMargins(10, 10, 10, 10)
            cl.setSpacing(3)
            b = label(p["id"].upper(), "display", 14, 700, spacing=0.08)
            b.setAlignment(Qt.AlignCenter)
            d = label(p["detail"], "body", 11, 400, T.DIM)
            d.setAlignment(Qt.AlignCenter)
            cl.addWidget(b)
            cl.addWidget(d)
            r = label("TARGET" if p["id"] == self.cat.preset_recommended else "", "mono", 9.5, 600, T.GREEN)
            r.setAlignment(Qt.AlignCenter)
            r.setFixedHeight(14)
            cl.addWidget(r)
            card.clicked.connect(lambda p=p: self.pick_preset(p["id"]))
            pg.addWidget(card, 0, i)
            pg.setColumnStretch(i, 1)
        L.addLayout(pg)
        note = "Faces, signs and screen text always stay full. Custom: change single rows in the Graphics tab."
        if self.cat.presets_coming:
            note += " Presets are stored now and written once the texture switches land."
        L.addWidget(para(note, 14))
        L.addStretch(1)

    def _render_session(self):
        L = self.side_l
        L.addWidget(h2("Your last session"))
        sess = self.st.get("session")
        if not sess:
            L.addWidget(h3("No session yet", SIDE_IN))
            L.addWidget(para(f"No summary.json under {self.cfg.path('runs_dir')} yet.", 13))
        else:
            L.addWidget(h3(sess.get("title") or "Last run", SIDE_IN))
            ch = self.st.get("chart")
            if ch:
                L.addWidget(Chart(ch[0], ch[1], SIDE_IN, 120))
                L.addWidget(legend())
            st = sess["stats"]
            fa, fm_, fr, f6 = st.get("fps_avg"), st.get("fps_med"), st.get("free_low_gb"), st.get("frame_ms_at_6k")
            L.addWidget(stats_grid([
                (fmt(fa), "fps average", "" if fa is None else ("ok" if fa >= 20 else "bad")),
                (fmt(fm_), "fps steady median", "" if fm_ is None else ("ok" if fm_ >= 20 else "bad")),
                (fmt(fr, " GB"), "lowest free RAM", "" if fr is None else ("ok" if fr >= 4 else "bad")),
                (fmt(f6, " ms"), "frame time at 6k draws", ""),
            ]))
        L.addWidget(h2("Goal"))
        L.addWidget(para("20 fps everywhere on the map, memory first, quality last.", 14))
        L.addStretch(1)

    def pick_version(self, vid: str):
        self.sel.set_version(vid)
        self.changed()

    def pick_preset(self, pid: str):
        self.sel.apply_preset(pid)
        self.changed()

    # ----- list tabs -----
    def tab_rows(self):
        return self.cat.tab_settings(self.current_tab)

    def _render_list(self):
        rows = self.tab_rows()
        on_page, pages = page_rows(rows, self.page)
        self._rows = {}
        for s in on_page:
            r = RowWidget(s, self.sel, s.id == self.focus_id)
            r.clicked.connect(lambda s=s: self.set_focus(s.id))
            r.picker.stepped.connect(lambda d, s=s: self.step(s.id, d))
            self.main_l.addWidget(r)
            self._rows[s.id] = r
        self.main_l.addStretch(1)
        bar = QFrame(objectName="pages")
        bl = QHBoxLayout(bar)
        bl.setContentsMargins(0, 0, 0, 0)
        bl.setSpacing(8)
        if pages > 1:
            pp = QPushButton("◀ Page")
            np_ = QPushButton("Page ▶")
            for b in (pp, np_):
                b.setFont(T.font("mono", 11.5))
                b.setFocusPolicy(Qt.NoFocus)
            pp.setEnabled(self.page > 0)
            np_.setEnabled(self.page < pages - 1)
            pp.clicked.connect(lambda: self.turn_page(-1))
            np_.clicked.connect(lambda: self.turn_page(1))
            bl.addWidget(pp)
            bl.addWidget(label(f"{self.page + 1} / {pages}", "mono", 11.5, 400, T.FAINT))
            bl.addWidget(np_)
        bl.addStretch(1)
        bar.setFixedHeight(26)
        self.main_l.addWidget(bar)

    def row_widget(self, sid: str):
        return self._rows.get(sid)

    def _render_info(self):
        L = self.side_l
        s = self.cat.setting(self.focus_id)
        sel = self.sel
        L.addWidget(h2("Selected setting"))
        L.addWidget(h3(s.name, SIDE_IN))
        L.addWidget(para(s.detail, 14))
        kv = QGridLayout()
        kv.setHorizontalSpacing(12)
        kv.setVerticalSpacing(6)
        r = 0

        def add(k, w):
            nonlocal r
            kv.addWidget(label(k, "body", 12.5, 400, T.FAINT), r, 0, Qt.AlignTop)
            kv.addWidget(w, r, 1)
            r += 1
        kind, text = STATUS_BADGES.get(s.status, ("rec", "PROVEN"))
        bw = QWidget()
        bl = QHBoxLayout(bw)
        bl.setContentsMargins(0, 0, 0, 0)
        bl.setSpacing(6)
        bl.addWidget(badge(kind, text))
        if s.coming and not s.rejected:
            bl.addWidget(badge("test", "COMING"))
        bl.addStretch(1)
        add("Status", bw)
        add("Recommended", label(sel.version.defaults.get(s.id, s.recommended), "body", 12.5))
        add("Tested", label(s.tested, "body", 12.5, wrap=True))
        unlocked = s.unlocked(sel.version_id)
        if not unlocked:
            if s.rejected:
                where = "Disabled after testing"
            else:
                where = "In " + ", ".join(v.name for v in self.cat.versions if s.versions and v.id in s.versions)
            add("Available", label(where, "body", 12.5, wrap=True))
        elif not s.needs_met(sel.values):
            need = ", ".join(f"{self.cat.setting(k).name} {v}" for k, v in s.needs.items())
            add("Needs", label(need, "body", 12.5, wrap=True))
        kv.setColumnStretch(1, 1)
        L.addLayout(kv)
        L.addWidget(mono(s.tech))
        if unlocked and not s.coming:
            sw = s.switches_text(sel.values.get(s.id, s.recommended))
            if sw:
                L.addWidget(mono("Writes: " + sw, 11, T.DIM))
        L.addStretch(1)

    # ----- test bench -----
    def _bench_item(self):
        try:
            return self.cat.bench_item(self.sel.values.get("tbsetting"))
        except KeyError:
            return None

    def _bench_seconds(self) -> int:
        return 900 if str(self.sel.values.get("tblen", "")).startswith("15") else 480

    def _render_bench(self):
        L = self.side_l
        b = self._bench_item()
        name = self.sel.values.get("tbsetting", "")
        L.addWidget(h2("Test bench"))
        L.addWidget(h3(f"{name}: on vs off", SIDE_IN))
        mins = 20 if self._bench_seconds() == 480 else 35
        L.addWidget(para(f"Runs after the current test, about {mins} minutes for both.", 14))
        q = button("Queue A/B test" if b and not b.get("coming") else "Coming: not in a build yet", accent=True)
        q.setEnabled(bool(b) and not b.get("coming"))
        q.clicked.connect(self.queue_ab)
        L.addWidget(q)
        pr = self.st.get("pair")
        if pr:
            L.addWidget(h2(f"Last result · {pr['pair']}"))
            on = next((a for a in pr["arms"] if "-on-" in a["name"] or a["arm"].startswith("B")), None)
            off = next((a for a in pr["arms"] if a is not on), None)

            def both(key, unit="", conv=None):
                vals = []
                for a in (on, off):
                    v = a["metrics"].get(key) if a else None
                    if v is not None and conv:
                        v = conv(v)
                    vals.append(fmt(v, unit))
                return " / ".join(vals)
            L.addWidget(stats_grid([
                (both("fps_med"), "fps steady median · on / off", ""),
                (both("frame_ms_at_6k"), "ms at 6k draws · on / off", ""),
                (both("free_low_mib", "", lambda m: round(m / 1024, 1)), "free RAM low GB · on / off", ""),
                (both("pages_p95"), "paging p95 · on / off", ""),
            ]))
        else:
            L.addWidget(h2("Last result"))
            L.addWidget(para("No finished pair in the done list yet.", 13))
        queue = self.st.get("queue", [])
        L.addWidget(h2(f"Queue · {len(queue)} left"))
        cur = self.st.get("current")
        items = []
        for line in queue[:4]:
            p = benchq.parse_line(line)
            mins_ = f"{(p['seconds'] or 0) // 60} min"
            items.append((f"{p['name']} · {mins_}", "running" if p["name"] == cur else "", p["name"] == cur))
        if len(queue) > 4:
            items.append((f"+{len(queue) - 4} more", "", False))
        if items:
            L.addWidget(StepList(items, SIDE_IN))
        else:
            L.addWidget(para("The queue is empty.", 13))
        tail = [x for x in self.st.get("tail", []) if x.strip()][-2:]
        for t in tail:
            lb = mono("", 10.5, T.FAINT, wrap=False)
            elide(lb, t, SIDE_IN)
            L.addWidget(lb)
        L.addStretch(1)

    def queue_ab(self):
        b = self._bench_item()
        if not b:
            return
        qf = self.cfg.path("queue_file")
        try:
            lines = benchq.make_pair_lines(b, self._bench_seconds(), self.sel.values.get("tbroute", ""),
                                           benchq.read_lines(qf), benchq.read_done(self.cfg.path("done_file")))
            benchq.append_lines(qf, lines)
        except (benchq.QueueLineError, OSError) as e:
            self.say(f"Not queued: {e}", bad=True)
            return
        self.say(f"Queued {lines[0].split('|')[0]} and {lines[1].split('|')[0]} in {qf.name}")
        self.refresh_status_now()

    # ----- repos -----
    def _builds(self):
        out = []
        for v in self.cat.versions:
            facts = self._build_json(v.build)
            src = " · ".join(x for x in (facts.get("branch"), f"vm-out\\{v.build}") if x)
            out.append({"key": "v:" + v.id, "name": f"{v.name} · {v.build}", "src": src,
                        "commit": str(facts.get("commit") or "—")[:8], "build": v.build, "pull": False})
        for p in repos.load_pulls(self.cfg):
            out.append({"key": "p:" + p["name"], "name": p["name"], "src": f"{p.get('url', '')} · {p.get('ref', '')}",
                        "commit": p.get("commit", "—"), "build": p["name"], "pull": True})
        return out

    def _build_json(self, build: str) -> dict:
        """build.json beside a build's exe (ticket 169): its commit and branch, when there."""
        try:
            d = json.loads((self.cfg.path("vm_out_dir") / build / "build.json").read_text(encoding="utf-8-sig"))
            return d if isinstance(d, dict) else {}
        except (OSError, ValueError):
            return {}

    def _render_repos(self):
        L = self.main_l
        L.addWidget(h2("Pull a custom repo"))
        row = QHBoxLayout()
        row.setSpacing(8)
        self.url_in = QLineEdit(self.repo_url, objectName="in")
        self.url_in.setPlaceholderText("https://github.com/owner/repo")
        self.ref_in = QLineEdit(self.repo_ref, objectName="in")
        self.ref_in.setPlaceholderText("branch or commit")
        for w in (self.url_in, self.ref_in):
            w.setFont(T.font("mono", 13))
            w.setFixedHeight(38)
        self.ref_in.setFixedWidth(200)
        self.url_in.textChanged.connect(lambda t: setattr(self, "repo_url", t.strip()))
        self.ref_in.textChanged.connect(lambda t: setattr(self, "repo_ref", t.strip()))
        self.url_in.returnPressed.connect(self.pull_build)
        self.ref_in.returnPressed.connect(self.pull_build)
        go = button("PULL + BUILD", accent=True)
        go.setFixedSize(160, 38)
        go.setEnabled(not self.pull["running"])
        go.clicked.connect(self.pull_build)
        row.addWidget(self.url_in, 1)
        row.addWidget(self.ref_in)
        row.addWidget(go)
        L.addLayout(row)
        L.addWidget(para("Fetches the code into its own folder, then hands it to the build path (vm-build.sh). "
                         "The network is used only to fetch the code; the game itself stays offline.", 12.5))
        L.addSpacing(6)
        L.addWidget(h2("Your builds"))
        builds = self._builds()
        on_page, pages = page_rows(builds, self.page, REPOS_PER_PAGE)
        status = self.st.get("builds", {})
        for b in on_page:
            r = Clickable(objectName="row")
            r.setFixedHeight(52)
            r.setProperty("current", b["key"] == self.repo_focus)
            g = QHBoxLayout(r)
            g.setContentsMargins(10, 0, 12, 0)
            g.setSpacing(10)
            n = label("", "body", 14, 500)
            elide(n, b["name"], 236)
            n.setFixedWidth(236)
            src = mono("", 11, T.FAINT, wrap=False)
            elide(src, b["src"], 200)
            src.setFixedWidth(200)
            cm = mono(b["commit"], 11, T.FAINT, wrap=False)
            cm.setFixedWidth(70)
            g.addWidget(n)
            g.addWidget(src)
            g.addWidget(cm)
            stv = status.get(b["build"], "…")
            if self.pull["running"] and self.pull["name"] == b["build"]:
                stv = "building"
            kind, text = {"built": ("rec", "BUILT"), "failed": ("off", "FAILED"), "building": ("test", "BUILDING")}.get(stv, ("new", "NOT BUILT"))
            g.addWidget(badge(kind, text))
            note = "your play build" if b["key"] == "v:stable" else ("pull · Remove deletes its folder" if b["pull"] else "")
            nl = label("", "body", 12, 400, T.DIM)
            elide(nl, note, 150)
            g.addWidget(nl)
            g.addStretch(1)
            r.clicked.connect(lambda k=b["key"]: self.focus_repo(k))
            L.addWidget(r)
        L.addStretch(1)
        bar = QFrame(objectName="pages")
        bl = QHBoxLayout(bar)
        bl.setContentsMargins(0, 0, 0, 0)
        bl.setSpacing(8)
        if pages > 1:
            pp, np_ = QPushButton("◀ Page"), QPushButton("Page ▶")
            for b_ in (pp, np_):
                b_.setFont(T.font("mono", 11.5))
                b_.setFocusPolicy(Qt.NoFocus)
            pp.setEnabled(self.page > 0)
            np_.setEnabled(self.page < pages - 1)
            pp.clicked.connect(lambda: self.turn_page(-1))
            np_.clicked.connect(lambda: self.turn_page(1))
            bl.addWidget(pp)
            bl.addWidget(label(f"{self.page + 1} / {pages}", "mono", 11.5, 400, T.FAINT))
            bl.addWidget(np_)
        bl.addStretch(1)
        bar.setFixedHeight(26)
        L.addWidget(bar)

    def _render_repo_side(self):
        L = self.side_l
        L.addWidget(h2("Build progress"))
        pu = self.pull
        if pu["name"]:
            L.addWidget(h3(f"{pu['name']} · {pu['ref']}", SIDE_IN))
            items = []
            for s in repos.STEPS:
                state = pu["steps"].get(s, "")
                items.append((s, state, state == "now"))
            L.addWidget(StepList(items, SIDE_IN))
            for t in pu["lines"][-4:]:
                lb = mono("", 10.5, T.FAINT, wrap=False)
                elide(lb, t, SIDE_IN)
                L.addWidget(lb)
        else:
            L.addWidget(h3("No pull running", SIDE_IN))
            L.addWidget(para("Give an address and a branch or commit, then PULL + BUILD.", 13))
        L.addWidget(h2("Rules"))
        L.addWidget(para("Only repos you add here. Each pull gets its own folder; your saves, the game folder and "
                         "the Stable build are never touched. Remove deletes only that pull's folder.", 13))
        L.addStretch(1)
        row = QHBoxLayout()
        row.setSpacing(8)
        up = button("Update all")
        up.setEnabled(not pu["running"] and bool(repos.load_pulls(self.cfg)))
        up.clicked.connect(self.update_all)
        rm = button("Remove build")
        rm.setEnabled(bool(self.repo_focus and self.repo_focus.startswith("p:")) and not pu["running"])
        rm.clicked.connect(self.remove_build)
        row.addWidget(up)
        row.addWidget(rm)
        row.addStretch(1)
        L.addLayout(row)

    def focus_repo(self, key: str):
        self.repo_focus = key
        self.render()

    def pull_build(self, url: str | None = None, ref: str | None = None):
        url = (url or self.repo_url).strip()
        ref = (ref or self.repo_ref).strip()
        if self.pull["running"]:
            self.say("A pull is already running.", bad=True)
            return
        try:
            repos.check_url(url)
            repos.check_ref(ref)
        except ValueError as e:
            self.say(str(e), bad=True)
            return
        name = repos.pull_name(url, ref)
        self.pull.update(name=name, ref=ref, steps={}, lines=[], running=True)
        self.repo_focus = "p:" + name
        b = self.bridge

        def work():
            rc = 1
            try:
                rc = repos.run_pull(self.cfg, url, ref, on_step=b.pull_step.emit, log=b.pull_line.emit)
            except Exception as e:  # noqa: BLE001 - shown to Jon, never swallowed
                b.pull_line.emit(f"error: {e}")
            b.pull_done.emit(rc)
        threading.Thread(target=work, daemon=True).start()
        self.render()

    def update_all(self):
        pulls = repos.load_pulls(self.cfg)
        self.pull["queue"] = [(p["url"], p["ref"]) for p in pulls if p.get("url") and p.get("ref")]
        self._next_pull()

    def _next_pull(self):
        if self.pull["queue"]:
            url, ref = self.pull["queue"].pop(0)
            self.pull_build(url, ref)

    def _pull_step(self, step: str):
        steps = self.pull["steps"]
        for k, v in steps.items():
            if v == "now":
                steps[k] = "done"
        if step == "Failed":
            for k, v in steps.items():
                if v == "now":
                    steps[k] = "failed"
        else:
            steps[step] = "now"
        if self.current_tab == "Repos":
            self._render_side_only()

    def _pull_line(self, line: str):
        self.pull["lines"] = (self.pull["lines"] + [line])[-50:]
        if self.current_tab == "Repos":
            self._render_side_only()

    def _pull_done(self, rc: int):
        self.pull["running"] = False
        st = repos.build_status(self.cfg, self.pull["name"]) if self.pull["name"] else "not built"
        result = {"built": "exe present", "failed": "BUILD-FAILED"}.get(st, f"exit {rc}")
        for k, v in self.pull["steps"].items():
            if v == "now":
                self.pull["steps"][k] = "done" if rc == 0 else "failed"
        self.pull["steps"]["Result"] = result
        self.say(f"{self.pull['name']}: {result}", bad=(rc != 0 or st == "failed"))
        self.refresh_status_now()
        self._next_pull()

    def remove_build(self):
        if not (self.repo_focus and self.repo_focus.startswith("p:")):
            return
        name = self.repo_focus[2:]
        try:
            repos.remove_pull(self.cfg, name)
        except (ValueError, OSError) as e:
            self.say(f"Not removed: {e}", bad=True)
            return
        self.repo_focus = None
        self.say(f"Removed {name} (its folder only).")
        self.render()

    # ---------- actions ----------
    def show_tab(self, tab: str):
        self.current_tab = tab
        self.page = 0
        rows = self.cat.tab_settings(tab) if tab not in ("Play", "Repos") else []
        self.focus_id = rows[0].id if rows else None
        self.render()

    def next_tab(self, d: int = 1):
        self.show_tab(TABS[(TABS.index(self.current_tab) + d) % len(TABS)])

    def set_focus(self, sid: str):
        self.focus_id = sid
        self.render()

    def step(self, sid: str, d: int):
        self.focus_id = sid
        if self.sel.step(sid, d):
            self.changed()
        else:
            self.render()

    def move(self, d: int):
        rows = self.tab_rows()
        ids = [s.id for s in rows]
        if not ids:
            return
        i = ids.index(self.focus_id) if self.focus_id in ids else 0
        j = max(0, min(len(ids) - 1, i + d))
        self.focus_id = ids[j]
        self.page = j // PER_PAGE
        self.render()

    def turn_page(self, d: int):
        self.page += d
        if self.current_tab not in ("Play", "Repos"):
            on_page, _ = page_rows(self.tab_rows(), self.page)
            self.page = max(0, self.page)
            if on_page:
                self.focus_id = on_page[0].id
        self.render()

    def recommended(self):
        self.sel.recommended()
        self.changed()

    def reset(self):
        self.sel.reset()
        self.changed()

    def play(self):
        try:
            kw = {"processes": self.processes()}
            if self.popen:
                kw["popen"] = self.popen
            name, path = start_play(self.sel, self.cfg, **kw)
        except GameRunning as e:
            self.say(f"Refused: {e}", bad=True)
            return
        except OSError as e:
            self.say(f"Could not start: {e}", bad=True)
            return
        self.say(f"Started {name} ({self.sel.version.name}, {len(self.sel.switch_set())} switches)")

    # ---------- keys ----------
    def eventFilter(self, obj, ev):
        if ev.type() == QEvent.KeyPress and isinstance(obj, QWidget) and obj.window() is self:
            if self.handle_key(ev):
                return True
        return False

    def handle_key(self, ev) -> bool:
        fw = QApplication.focusWidget()
        k = ev.key()
        if isinstance(fw, QLineEdit):
            if k == Qt.Key_Escape:
                fw.clearFocus()
                self.setFocus()
                return True
            return False
        if k == Qt.Key_Tab:
            self.next_tab(1)
            return True
        if k == Qt.Key_Backtab:
            self.next_tab(-1)
            return True
        if self.current_tab in ("Play", "Repos"):
            if self.current_tab == "Play" and k in (Qt.Key_Left, Qt.Key_Right):
                ids = [v.id for v in self.cat.versions]
                i = ids.index(self.sel.version_id)
                self.pick_version(ids[max(0, min(len(ids) - 1, i + (1 if k == Qt.Key_Right else -1)))])
                return True
            if self.current_tab == "Play" and k in (Qt.Key_Up, Qt.Key_Down):
                ids = [p["id"] for p in self.cat.presets]
                i = ids.index(self.sel.preset) if self.sel.preset in ids else 0
                self.pick_preset(ids[max(0, min(len(ids) - 1, i + (1 if k == Qt.Key_Down else -1)))])
                return True
            return False
        if k == Qt.Key_Left and self.focus_id:
            self.step(self.focus_id, -1)
            return True
        if k == Qt.Key_Right and self.focus_id:
            self.step(self.focus_id, 1)
            return True
        if k == Qt.Key_Down:
            self.move(1)
            return True
        if k == Qt.Key_Up:
            self.move(-1)
            return True
        if k == Qt.Key_PageDown:
            self.turn_page(1)
            return True
        if k == Qt.Key_PageUp:
            self.turn_page(-1)
            return True
        return False

    # ---------- status ----------
    def collect_status(self) -> dict:
        cfg = self.cfg
        rd = cfg.path("runs_dir")
        procs = self.processes()
        game = game_running(procs, cfg.get("game_process", "victory.exe"))
        tail = runs.tail(cfg.path("runner_log"), 200)
        cur = runs.current_run(tail)
        flags = runs.suite_flags(rd, int(cfg.get("suite_flag_minutes", 90)))
        qlines = benchq.read_lines(cfg.path("queue_file"))
        done = benchq.read_done(cfg.path("done_file"))
        session, chart = None, None
        p = runs.newest_summary(rd)
        if p:
            s = runs.load_summary(p)
            if s is not None:
                title = s.get("run") or p.parent.name.removeprefix("victory-")
                session = {"title": title, "stats": runs.session_stats(s), "path": str(p)}
                csvp = runs.find_per_second_csv(p.parent, cfg.get("per_second_csv", []))
                chart = runs.read_per_second(csvp) if csvp else None
        builds = {}
        for v in self.cat.versions:
            builds[v.build] = repos.build_status(cfg, v.build)
        for pl in repos.load_pulls(cfg):
            builds[pl["name"]] = repos.build_status(cfg, pl["name"])
        return {"game": game, "busy": runs.pc_busy(game, flags, cur), "queue": benchq.pending_queue(qlines, done),
                "current": cur, "tail": tail[-3:], "pair": runs.last_pair_results(qlines, done, rd),
                "session": session, "chart": chart, "builds": builds}

    def refresh_status_now(self):
        self._apply_status(self.collect_status())

    def _poll(self):
        if self._status_busy:
            return
        self._status_busy = True

        def work():
            try:
                st = self.collect_status()
            except Exception:  # noqa: BLE001 - a bad file must not stop the polling
                st = None
            self._status_busy = False
            if st is not None:
                self.bridge.status.emit(st)
        self._pool.submit(work)

    def _apply_status(self, st: dict):
        changed = {k for k in st if st.get(k) != self.st.get(k)}
        self.st = st
        self._render_pc()
        side_keys = {"Play": {"session", "chart"}, "Test Bench": {"queue", "current", "tail", "pair"},
                     "Repos": {"builds"}}.get(self.current_tab, set())
        if changed & side_keys:
            if self.current_tab == "Repos":
                self.render()
            else:
                self._render_side_only()

    def _detect_hw(self):
        from ..hardware import detect
        try:
            self.bridge.hardware.emit(detect(self.cfg))
        except Exception:  # noqa: BLE001
            pass

    def _apply_hardware(self, hw: dict):
        self.hw = hw
        self._render_hw()

    def closeEvent(self, e):
        self._save_state()
        self.timer.stop()
        QApplication.instance().removeEventFilter(self)
        self._pool.shutdown(wait=False, cancel_futures=True)
        super().closeEvent(e)
