"""Система: процессор, память и место на дисках — полосками, с той же шапкой и плашкой, что у остальных виджетов."""
from lang import tr
import time

import psutil
from PySide6.QtCore import QRectF, Qt, QTimer
from PySide6.QtGui import QPainter
from PySide6.QtWidgets import QWidget

from core import SHADOW, DesktopWidget, activity, grid, grid_rows, open_uri
from widgets import kit

TOP, ROW = 48, 26   # первая строка под шапкой и шаг строк


def gb(n):
    return tr("{:.0f} ГБ").format(n / 1024 ** 3)


def level(percent):
    """Цвет полоски: спокойный, заметный, тревожный."""
    return kit.RED if percent > 85 else kit.AMBER if percent > 65 else kit.GREEN


class SystemWidget(DesktopWidget):
    key = "system"
    title = tr("Система")
    description = tr("Процессор, память, место на дисках")

    def __init__(self, **kw):
        super().__init__(**kw)
        self.disks = [p.mountpoint for p in psutil.disk_partitions(all=False)
                      if p.fstype and "cdrom" not in p.opts]
        self.rows = {name: (0.0, "") for name in [tr("ЦП"), tr("Память")] + [d.rstrip("\\") for d in self.disks]}
        self.disks_read = 0.0
        psutil.cpu_percent()  # первый вызов всегда 0 — «прогреваем»
        self.timer = QTimer(self, interval=2000, timeout=self.update_stats)
        self.timer.start()
        self.update_stats()
        self.fit_rows()

    def fit_rows(self):
        """2 ячейки в ширину, высота — по числу строк, целыми ячейками."""
        need = TOP + len(self.rows) * ROW + 10
        w, h = grid(2, 1)[0] + 2 * SHADOW, grid(1, grid_rows(need))[1] + 2 * SHADOW
        if (self.width(), self.height()) != (w, h):
            QWidget.setFixedSize(self, w, h)

    def double_click(self):
        open_uri("taskmgr.exe")  # диспетчер задач

    def update_stats(self):
        if activity.paused(self):
            return
        cpu = psutil.cpu_percent()
        self.rows[tr("ЦП")] = (cpu, f"{cpu:.0f}%")
        mem = psutil.virtual_memory()
        self.rows[tr("Память")] = (mem.percent, f"{mem.used / 1024 ** 3:.1f}/{gb(mem.total)}")
        now = time.monotonic()
        if now - self.disks_read >= 30:  # место на дисках меняется медленно, а спрашивать его у Windows — обращение к диску
            self.disks_read = now
            for d in self.disks:
                try:
                    u = psutil.disk_usage(d)
                except OSError:
                    continue
                self.rows[d.rstrip("\\")] = (u.percent, tr("своб. {}").format(gb(u.free)))
        self.update()

    def state(self):
        cpu, mem = self.rows[tr("ЦП")][0], self.rows[tr("Память")][0]
        if cpu > 85 or mem > 90:
            return tr("перегрузка"), kit.RED
        if cpu > 65 or mem > 80:
            return tr("нагрузка"), kit.AMBER
        return tr("норма"), kit.GREEN

    def paintEvent(self, event):
        super().paintEvent(event)  # стекло
        key = tuple((round(v), t) for v, t in self.rows.values())
        self.paint_layer(key, self._content)

    def _content(self, p):
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        r = QRectF(self.card())
        fg, dim, track = kit.ink(self)
        x, w = r.left() + 18, r.width() - 36
        label, color = self.state()
        cw = kit.chip(p, r, label, color, bool(self.dark))
        kit.text(p, QRectF(x, r.top() + 14, w - cw - 6, 22), tr("Система"), fg, 16, "Segoe UI Semibold", elide=True)
        name_w, value_w = 62, 92
        for i, (name, (percent, value)) in enumerate(self.rows.items()):
            y = r.top() + TOP + i * ROW
            kit.text(p, QRectF(x, y, name_w, 18), name, fg, 12, elide=True)
            kit.bar(p, QRectF(x + name_w, y + 6, w - name_w - value_w - 10, 6), percent / 100, level(percent), track)
            kit.text(p, QRectF(x + w - value_w, y, value_w, 18), value, dim, 12, align=Qt.AlignRight | Qt.AlignVCenter)
