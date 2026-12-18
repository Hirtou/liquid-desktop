"""Снег (10.12.2026; с любой темой — отдельный переключатель в «Темах»).

Падающий снег — Rust-модуль liquid_snow (rust_snow/): окно на главный монитор, кадр рисует видеокарта
(Direct2D + DirectComposition), клики насквозь, в снимки не попадает. Первая версия на Qt копировала 8 МБ
на кадр (UpdateLayeredWindow): виджеты +90% ядра, DWM ~90% — её убрали. Падает, только когда стол виден.

На верхнем крае виджетов со временем наметает сугроб (snow_level, рисует core._snowcap). Тащишь виджет — с него
сыплется снег (shed -> liquid_snow.burst, комки рисует то же окно снегопада), сугроб понемногу тает. Если снегопад
не идёт (второй монитор, стол закрыт) — сугроб осыпается разом окошком размером с виджет (Crumble)."""
import random
import time

from PySide6.QtCore import QObject, QPointF, QRect, Qt, QTimer
from PySide6.QtGui import QColor, QGuiApplication, QPainter
from PySide6.QtWidgets import QWidget

import applog
import core
import glass
from core import activity

FPS = 30
GROW = 90.0  # за столько секунд сугроб на виджете вырастает целиком
LIFE = 1.4   # сколько живёт осыпание


def enabled():
    return core.snow_on()


class Crumble(QWidget):
    """Комки снега, слетающие с виджета: окно чуть шире карточки и вниз от неё, клики насквозь, само закрывается."""

    def __init__(self, w, lvl):
        super().__init__(None, Qt.FramelessWindowHint | Qt.Tool | Qt.WindowTransparentForInput
                         | Qt.WindowDoesNotAcceptFocus)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setAttribute(Qt.WA_DeleteOnClose)
        card = w.card()
        k = w.scale()
        top_left = w.mapToGlobal(card.topLeft() * k)
        width = card.width() * k
        pad = 60
        self.setGeometry(QRect(top_left.x() - pad, top_left.y() - 40, int(width) + 2 * pad, 520))
        r0 = core.RADIUS * k * 0.7
        rnd = random.Random()
        self.chunks = []  # [x, y, vx, vy, r]
        for _ in range(int(12 + 40 * lvl * width / 352)):
            self.chunks.append([pad + rnd.uniform(r0, width - r0), 40 - rnd.uniform(0, 8 * lvl),
                                rnd.uniform(-60, 60), rnd.uniform(-150, -20), rnd.uniform(1.4, 3.4)])
        self.t0 = self.last = time.monotonic()
        self.timer = QTimer(self, interval=1000 // FPS, timeout=self.step)
        self.timer.start()
        self.show()
        hwnd = int(self.winId())
        glass.exclude_from_capture(hwnd)  # стекло виджетов не пересчитывается из-за комков
        above = glass.above_desktop(hwnd)  # не поверх окон — как виджеты
        if above != -1:
            glass.user32.SetWindowPos(hwnd, glass.wt.HWND(above), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)

    def step(self):
        now = time.monotonic()
        dt = min(0.1, now - self.last)
        self.last = now
        if now - self.t0 > LIFE:
            self.timer.stop()
            self.close()
            return
        for c in self.chunks:
            c[3] += 1100 * dt
            c[2] *= 0.985
            c[0] += c[2] * dt
            c[1] += c[3] * dt
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(Qt.NoPen)
        a = max(0.0, min(1.0, (LIFE - (time.monotonic() - self.t0)) / 0.5))
        c = QColor(255, 255, 255, int(240 * a))
        p.setBrush(c)
        for x, y, vx, vy, r in self.chunks:
            p.drawEllipse(QPointF(x, y), r, r * 0.9)
        p.end()


try:
    import liquid_snow
except Exception as _e:  # нет модуля (сборка без него) — только сугробы
    liquid_snow = None
    _why = _e


class Snow(QObject):
    def __init__(self):
        super().__init__()
        self.state = QTimer(self, interval=500, timeout=self.check)
        self.state.start()
        self.live = []
        self.hwnd = 0
        self.shown = False
        self.rect = None
        self.ticks = 0
        if liquid_snow is None:
            applog.warn(f"снег: модуль liquid_snow не загрузился ({_why}) — без падающего снега")

    def check(self):
        try:
            self.ticks += 1
            on = enabled()
            self.fall(on and not paused and self.falling_now())
            if self.ticks % 2 == 0:  # сугробы — раз в секунду
                if on:
                    self.grow()
                else:
                    self.melt()
        except Exception as e:  # снег — украшение: ошибка не должна мешать виджетам
            applog.error("snow.check", e)
            self.state.stop()

    # ---------- падающий снег ----------
    def falling_now(self):
        """Стол виден: не игра, не «Двигать виджеты», окно впереди не закрывает почти все мониторы
        (развёрнутое окно на одном — на другом снег идёт)."""
        if activity.mode == "fullscreen" or activity.editing:
            return False
        cover = activity.cover
        if cover is not None:
            l, t, r, b = cover
            total = hidden = 0.0
            for x, y, w, h, _ in screens():
                total += w * h
                hidden += max(0, min(r, x + w) - max(l, x)) * max(0, min(b, y + h) - max(t, y))
            if total and hidden >= 0.9 * total:
                return False
        return True

    def screen_rect(self):
        """Одно окно снега на все мониторы: прямоугольник, в который они все влезают (физ. пиксели)."""
        sc = screens()
        x0, y0 = min(s[0] for s in sc), min(s[1] for s in sc)
        x1, y1 = max(s[0] + s[2] for s in sc), max(s[1] + s[3] for s in sc)
        return x0, y0, x1 - x0, y1 - y0, QGuiApplication.primaryScreen().devicePixelRatio()

    def fall(self, want):
        if liquid_snow is None:
            return
        if want and not self.hwnd:
            x, y, w, h, k = self.screen_rect()
            self.rect = (x, y, w, h)
            # хлопьев — по площади: на один FullHD 150
            self.hwnd = liquid_snow.start(x, y, w, h, min(450, int(150 * sum(s[2] * s[3] for s in screens())
                                                                     / (1920 * 1080))), 24, k)
            applog.line(f"снег: liquid_snow {liquid_snow.VERSION}, {w}x{h}")
        if not self.hwnd:
            return
        if want:
            x, y, w, h, k = self.screen_rect()
            if (x, y, w, h) != self.rect:  # сменили разрешение или главный монитор
                self.rect = (x, y, w, h)
                liquid_snow.set_rect(x, y, w, h)
            if not self.shown:
                glass.user32.ShowWindow(self.hwnd, 4)  # SW_SHOWNOACTIVATE
                self.shown = True
            liquid_snow.set_running(True)
            above = glass.above_desktop(self.hwnd)  # прямо над рабочим столом, не поверх окон
            if above != -1:
                glass.user32.SetWindowPos(self.hwnd, glass.wt.HWND(above), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)
        elif self.shown:
            liquid_snow.set_running(False)
            glass.user32.ShowWindow(self.hwnd, 0)  # SW_HIDE
            self.shown = False

    def grow(self):
        if activity.mode == "fullscreen" or activity.editing:
            return
        for w in activity.widgets():
            if not w.isVisible() or activity.covered(w):
                continue
            old = getattr(w, "snow_level", 0.0)
            new = min(1.0, old + 1.0 / GROW)
            w.snow_level = new
            if round(new * 10) != round(old * 10):  # картинка сугроба меняется шагами по 0.1
                w.update()

    def melt(self):
        """Снег выключили — сугробы убрать."""
        for w in activity.widgets():
            if getattr(w, "snow_level", 0.0):
                w.snow_level = 0.0
                w.update()

    def crumble(self, w, lvl):
        now = time.monotonic()
        self.live = [t for t in self.live if now - t < LIFE]
        if len(self.live) >= 3:  # водят мышью по всем виджетам — больше трёх осыпаний сразу не нужно
            return
        self.live.append(now)
        Crumble(w, lvl)


_snow = None
paused = False  # команда «snowfall off» (замер нагрузки): падающий снег спрятан, сугробы остаются


def start():
    global _snow
    if _snow is None:
        _snow = Snow()
    return _snow


def crumble(w, lvl):
    if _snow is not None:
        try:
            _snow.crumble(w, lvl)
        except Exception as e:
            applog.error("snow.crumble", e)


def shed(w, n, vx, vy):
    """Сыпать n комков с верхнего края виджета w (скорость виджета vx, vy — логич. пикс/с) в окно снегопада.
    -> False, если снегопад сейчас не идёт (тогда пусть осыпается разом)."""
    if _snow is None or not _snow.shown or liquid_snow is None:
        return False
    card = w.card_on_screen()
    scr = QGuiApplication.screenAt(card.center())
    if scr is None:
        return False
    g, k = scr.geometry(), scr.devicePixelRatio()
    gx, gy = phys_origin(scr)
    r0 = core.RADIUS * w.scale() * 0.6
    liquid_snow.burst(gx + (card.left() + r0 - g.x()) * k, gy + (card.top() - g.y()) * k,
                      max(1.0, card.width() - 2 * r0) * k, int(n), vx * k, vy * k)
    return True


def phys_origin(scr):
    """Левый верхний угол монитора в физических пикселях (при разном масштабе мониторов — приблизительно)."""
    g, k = scr.geometry(), scr.devicePixelRatio()
    return round(g.x() * k), round(g.y() * k)


def screens():
    """Все мониторы: (x, y, ширина, высота, масштаб) в физических пикселях."""
    out = []
    for scr in QGuiApplication.screens():
        g, k = scr.geometry(), scr.devicePixelRatio()
        x, y = phys_origin(scr)
        out.append((x, y, round(g.width() * k), round(g.height() * k), k))
    return out


def refresh():
    """Переключатель поменяли — сразу вырастить или убрать сугробы."""
    if _snow is not None:
        _snow.check()
