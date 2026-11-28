"""No scroll bars: every tab's widgets fit the fixed 1280x760 window (offscreen Qt)."""
import pytest

pytest.importorskip("PySide6")

from PySide6.QtWidgets import QAbstractScrollArea, QApplication, QLabel, QScrollBar, QWidget  # noqa: E402

from launch_vi_app.ui.window import CLIENT_H, TABS, WINDOW_H, WINDOW_W, MainWindow  # noqa: E402

SAMPLE_HW = {"gpu": "RTX 3080 · 10 GB", "cpu": "i9-12900F · 16 cores", "ram": "32 GB"}


@pytest.fixture(scope="module")
def app():
    return QApplication.instance() or QApplication([])


@pytest.fixture
def win(app, pc, catalog):
    w = MainWindow(pc, catalog, hardware=SAMPLE_HW, poll=False, processes=lambda: [])
    w.show()
    app.processEvents()
    w.refresh_status_now()
    app.processEvents()
    yield w
    w.close()


def visible_widgets(root):
    return [w for w in root.findChildren(QWidget) if w.isVisibleTo(root) and w.isVisible()]


def check_fits(win, tab):
    problems = []
    rect = win.rect()
    for w in visible_widgets(win):
        if isinstance(w, QScrollBar):
            problems.append(f"{tab}: a scroll bar is showing ({w.parent().objectName()})")
        if isinstance(w, QAbstractScrollArea):
            problems.append(f"{tab}: a scroll area {w.objectName() or type(w).__name__}")
        g = w.geometry()
        tl = w.mapTo(win, g.topLeft() - g.topLeft())
        if tl.x() < 0 or tl.y() < 0 or tl.x() + w.width() > rect.width() + 1 or tl.y() + w.height() > rect.height() + 1:
            problems.append(f"{tab}: {type(w).__name__} '{w.objectName()}' {tl.x()},{tl.y()} {w.width()}x{w.height()} is outside the window")
        if isinstance(w, QLabel) and w.text() and not w.property("elide") and w.textFormat() != 1:
            fm = w.fontMetrics()
            cm = w.contentsMargins()
            avail_w = w.width() - cm.left() - cm.right()
            if w.wordWrap():
                need = w.heightForWidth(w.width())
                if need > w.height() + 2:
                    problems.append(f"{tab}: label '{w.text()[:40]}' needs {need}px, has {w.height()}px")
            elif "<" not in w.text():
                need = fm.horizontalAdvance(w.text())
                if need > avail_w + 2:
                    problems.append(f"{tab}: label '{w.text()[:40]}' needs {need}px wide, has {avail_w}px")
    return problems


def test_fixed_size(win):
    assert (win.width(), win.height()) == (WINDOW_W, CLIENT_H)
    assert CLIENT_H <= WINDOW_H
    assert win.minimumSize() == win.maximumSize()


@pytest.mark.parametrize("tab", TABS)
def test_every_tab_fits(app, win, tab):
    win.show_tab(tab)
    app.processEvents()
    assert win.current_tab == tab
    assert win.minimumSizeHint().height() <= CLIENT_H and win.minimumSizeHint().width() <= WINDOW_W
    assert check_fits(win, tab) == []


def test_tab_key_cycles(app, win):
    from PySide6.QtCore import QEvent, Qt
    from PySide6.QtGui import QKeyEvent
    win.show_tab("Play")
    for expect in TABS[1:] + TABS[:1]:
        QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Tab, Qt.NoModifier))
        app.processEvents()
        assert win.current_tab == expect


def test_arrow_keys_change_and_move(app, win):
    from PySide6.QtCore import QEvent, Qt
    from PySide6.QtGui import QKeyEvent
    win.show_tab("Graphics")
    assert win.focus_id == "console"
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Down, Qt.NoModifier))
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Down, Qt.NoModifier))
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Down, Qt.NoModifier))
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Down, Qt.NoModifier))
    assert win.focus_id == "cap"
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Right, Qt.NoModifier))
    assert win.sel.values["cap"] == "30"
    QApplication.sendEvent(win, QKeyEvent(QEvent.KeyPress, Qt.Key_Up, Qt.NoModifier))
    assert win.focus_id == "framegen"


def test_pages_when_more_than_seven(app, pc, catalog):
    from launch_vi_app.ui.window import page_rows
    rows = list(range(9))
    assert page_rows(rows, 0) == (list(range(7)), 2)
    assert page_rows(rows, 1) == ([7, 8], 2)
    assert page_rows(rows[:7], 0) == (list(range(7)), 1)


def test_rejected_rows_show_locked(app, win):
    win.show_tab("Memory")
    app.processEvents()
    row = win.row_widget("bar")
    assert row.property("locked") is True
    assert "REJECTED" in row.badge.text()


def test_queue_ab_from_bench(app, win, pc):
    win.show_tab("Test Bench")
    app.processEvents()
    win.sel.values["tbsetting"] = "Thin Draws"
    win.queue_ab()
    lines = pc.path("queue_file").read_text(encoding="ascii").splitlines()
    assert lines[-2].startswith("lvthin-on-1|jon-t1opt3-notwin.ps1|jon-drive|480|")
    assert lines[-1].startswith("lvthin-off-1|")


def test_play_refused_when_running(app, pc, catalog):
    w = MainWindow(pc, catalog, hardware=SAMPLE_HW, poll=False, processes=lambda: ["victory.exe"])
    w.play()
    assert "running" in w.status_text().lower()
    assert not list(pc.path("play_scripts_dir").glob("*.ps1")) if pc.path("play_scripts_dir").exists() else True
    w.close()
