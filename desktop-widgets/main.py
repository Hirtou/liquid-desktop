# Liquid Desktop — © 2026 Hirtou (https://github.com/Hirtou) · MIT License
"""Каталог виджетов: стеклянное окно (Liquid Acrylic), включает/выключает виджеты, живёт в трее."""
from lang import LANG, LANGS, tr
import os

# numpy считает поэлементно, матрицы не перемножает — пул потоков OpenBLAS ему не нужен, а без этого
# он при импорте заводит поток на каждое ядро и резервирует ~350 МБ памяти. Ставить до импорта numpy.
for _var in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS"):
    os.environ.setdefault(_var, "1")

# Автозапуск двойной: задача Планировщика (сразу при входе) и запись Run (запасная, Windows запускает её позже).
# Копия из автозапуска, которая видит, что программа уже запущена или ещё запускается, выходит здесь — до
# загрузки Qt и numpy, за доли секунды. Раньше проверка была только через сокет, а его первая копия поднимает
# через несколько секунд загрузки — при старте Windows вторая проскакивала, и работали две копии друг на друге.
import ctypes as _ct  # noqa: E402
import sys as _sys  # noqa: E402
_EARLY = None
if "--tray" in _sys.argv and "--cmd" not in _sys.argv and "--restart" not in _sys.argv:
    _k = _ct.WinDLL("kernel32", use_last_error=True)
    _k.CreateMutexW.restype = _ct.c_void_p
    _k.CreateMutexW.argtypes = [_ct.c_void_p, _ct.c_bool, _ct.c_wchar_p]
    _EARLY = _k.CreateMutexW(None, False, r"Local\LiquidDesktop.Widgets")
    if _ct.get_last_error() == 183:  # ERROR_ALREADY_EXISTS
        _sys.exit(0)

import ctypes
import ctypes.wintypes
import hashlib
import json
import sys
import threading
import time
import traceback
import winreg
from functools import lru_cache

import numpy as np
from PySide6.QtCore import (QEasingCurve, QEvent, QObject, QPoint, QPointF, QProcess, QPropertyAnimation, QRectF, Qt,
                            QTimer, Signal)
from PySide6.QtGui import (QBrush, QColor, QCursor, QFont, QFontMetricsF, QGuiApplication, QIcon, QLinearGradient, QPainter,
                           QImage, QPainterPath, QPen, QPixmap)
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtWidgets import (QAbstractButton, QApplication, QFrame, QGridLayout,
                               QHBoxLayout, QLabel, QLineEdit,
                               QMenu, QScrollArea, QSlider, QStackedWidget, QSystemTrayIcon, QVBoxLayout,
                               QWidget)

import applog
import bugreport
import ipc
import updater
import skins
import core
import glass
import icons
import page_island
import page_mods
import page_themes
import page_weather
import pagekit
import sections
import widgets
from core import RADIUS, ROOT, SHADOW, DesktopWidget, activity, config


def fix_https():
    """Сертификаты для https (погода, тексты песен, Spotify): системные Windows + свежий набор certifi.
    Только системных мало: в хранилище Windows бывает просроченный промежуточный сертификат, Python выбирает его
    и считает сайт «просроченным» (так было с Open-Meteo) — погода уходила на http, а тот подвисал до таймаута.
    Системные оставляем: там корневые сертификаты антивирусов, которые проверяют https."""
    import ssl
    try:
        import certifi
    except ImportError:
        return

    def context(*args, **kwargs):
        ctx = ssl.create_default_context(*args, **kwargs)
        try:
            ctx.load_verify_locations(certifi.where())
        except (OSError, ssl.SSLError) as ex:
            applog.error("https: certifi", ex)
        return ctx
    ssl._create_default_https_context = context


fix_https()

ACCENT = skins.ACCENT
COLUMNS = 4  # карточек в ряд
SCROLL_STYLE = """
QScrollArea, QScrollArea > QWidget > QWidget { background: transparent; }
QScrollBar:vertical { background: transparent; width: 6px; margin: 4px 0; }
QScrollBar::handle:vertical { background: rgba(128,128,140,110); border-radius: 3px; min-height: 40px; }
QScrollBar::handle:vertical:hover { background: rgba(128,128,140,170); }
QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page { height: 0; background: none; }
"""
GWL_STYLE, WS_MINIMIZEBOX, WS_SYSMENU = -16, 0x00020000, 0x00080000
APP_ID = "Liquid.DesktopWidgets"  # своё имя для панели задач (значок не от Python)


def make_icon():
    pix = QPixmap(64, 64)
    pix.fill(Qt.transparent)
    p = QPainter(pix)
    p.setRenderHint(QPainter.Antialiasing)
    p.setPen(Qt.NoPen)
    for i, color in enumerate(["#4b7bff", "#5ad1a0", "#ffc861", "#ff6b6b"]):
        p.setBrush(QColor(color))
        p.drawRoundedRect(4 + (i % 2) * 30, 4 + (i // 2) * 30, 26, 26, 6, 6)
    p.end()
    return QIcon(pix)


def _mix(a, b, t):
    return QColor(*(int(x + (y - x) * t) for x, y in zip(a.getRgb(), b.getRgb())))


def frame_ms():
    """Шаг анимаций окна по частоте монитора: на 180 Гц — 5 мс. Анимации Qt (QVariantAnimation) шагают
    по своему таймеру ~60 раз в секунду, и на 180-герцовом мониторе каталог выглядел дёрганым."""
    scr = QGuiApplication.primaryScreen()
    hz = scr.refreshRate() if scr is not None else 60.0
    return max(4, int(1000 / max(30.0, min(hz, 240.0))))


class Tween(QObject):
    """Плавный переход значения от start к end за duration мс по кривой — как QVariantAnimation
    (те же setStartValue / setEndValue / start / stop, сигналы valueChanged и finished), но кадр — по частоте
    монитора (frame_ms) и по точным часам: пропущенный кадр не замедляет анимацию."""

    valueChanged = Signal(float)
    finished = Signal()

    def __init__(self, parent=None, duration=250, easingCurve=None, startValue=0.0, endValue=1.0):
        super().__init__(parent)
        self.duration = duration
        self.curve = easingCurve if easingCurve is not None else QEasingCurve(QEasingCurve.Linear)
        self.a, self.b = startValue, endValue
        self.t0 = 0.0
        self.timer = QTimer(self, timeout=self._tick, timerType=Qt.PreciseTimer)

    def setStartValue(self, v):
        self.a = v

    def setEndValue(self, v):
        self.b = v

    def start(self):
        self.t0 = time.perf_counter()
        self.timer.start(frame_ms())
        self._tick()

    def stop(self):
        self.timer.stop()

    def _tick(self):
        t = min(1.0, (time.perf_counter() - self.t0) * 1000 / max(1, self.duration))
        self.valueChanged.emit(self.a + (self.b - self.a) * self.curve.valueForProgress(t))
        if t >= 1.0:
            self.timer.stop()
            self.finished.emit()


class SlideGhost(QWidget):
    """Снимок страницы на месте самой страницы, пока она въезжает: сдвиг и прозрачность — одной картинкой."""

    def __init__(self, page):
        super().__init__(page.parentWidget())
        self.pix = page.grab()
        self.setGeometry(page.geometry())
        self.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.opacity, self.dx = 0.0, 0
        self.show()
        self.raise_()

    def set(self, opacity, dx):
        self.opacity, self.dx = opacity, dx
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setOpacity(self.opacity)
        p.drawPixmap(self.dx, 0, self.pix)
        p.end()


class Switch(QAbstractButton):
    """Тумблер в духе ColorOS: бегунок едет с лёгким перелётом и пружинит назад,
    в пути вытягивается каплей, цвет перетекает; при нажатии бегунок растягивается."""

    def __init__(self):
        super().__init__(checkable=True, cursor=Qt.PointingHandCursor)
        self.setFixedSize(52, 30)
        self.pos_ = 0.0     # 0 — выкл, 1 — вкл (может чуть перелететь)
        self.color_ = 0.0   # 0..1 — цвет дорожки
        self.press = 0.0    # 0..1 — бегунок нажат
        curve = QEasingCurve(QEasingCurve.OutBack)
        curve.setOvershoot(2.2)
        self.anim = Tween(self, duration=420, easingCurve=curve)
        self.anim.valueChanged.connect(lambda v: self._set("pos_", v))
        self.fade = Tween(self, duration=260, easingCurve=QEasingCurve(QEasingCurve.InOutSine))
        self.fade.valueChanged.connect(lambda v: self._set("color_", v))
        self.squash = Tween(self, duration=140, easingCurve=QEasingCurve(QEasingCurve.OutCubic))
        self.squash.valueChanged.connect(lambda v: self._set("press", v))
        self.toggled.connect(self._animate)
        self.pressed.connect(lambda: self._run(self.squash, self.press, 1.0))
        self.released.connect(lambda: self._run(self.squash, self.press, 0.0))

    def _set(self, name, v):
        setattr(self, name, v)
        self.update()

    @staticmethod
    def _run(anim, start, end):
        anim.stop()
        anim.setStartValue(start)
        anim.setEndValue(end)
        anim.start()

    def _animate(self, on):
        self._run(self.anim, self.pos_, 1.0 if on else 0.0)
        self._run(self.fade, self.color_, 1.0 if on else 0.0)

    def set_quiet(self, on):
        """Переключить без анимации (при запуске)."""
        # идущая анимация (виджет только что выключили и тут же включили) иначе дорисует старое состояние:
        # тумблер оставался синим с бегунком слева
        self.anim.stop()
        self.fade.stop()
        self.blockSignals(True)
        self.setChecked(on)
        self.blockSignals(False)
        self.pos_ = self.color_ = 1.0 if on else 0.0
        self.update()

    _cache = {}  # готовые картинки тумблеров в покое: все одного размера — общий кэш на всё окно

    def paintEvent(self, event):
        moving = self.press or self.pos_ not in (0.0, 1.0) or self.color_ not in (0.0, 1.0)
        if moving:  # анимация — рисуем как есть
            p = QPainter(self)
            self._paint(p)
            p.end()
            return
        dpr = self.devicePixelRatioF()
        key = (self.pos_, self.color_, bool(self.window().dark), self.isEnabled(),
               skins.version, dpr, self.size().toTuple())
        pix = Switch._cache.get(key)
        if pix is None:  # в покое — готовой картинкой (каталог: 37 тумблеров в каждом кадре прокрутки)
            pix = QPixmap(int(self.width() * dpr), int(self.height() * dpr))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            q = QPainter(pix)
            self._paint(q)
            q.end()
            if len(Switch._cache) > 64:
                Switch._cache.clear()
            Switch._cache[key] = pix
        p = QPainter(self)
        p.drawPixmap(0, 0, pix)
        p.end()

    def _paint(self, p):
        p.setRenderHint(QPainter.Antialiasing)
        if not self.isEnabled():  # сейчас не поменять — бледный (без QGraphicsEffect: см. sections.set_active)
            p.setOpacity(0.4)
        dark = bool(self.window().dark)
        off = QColor(255, 255, 255, 46) if dark else QColor(0, 0, 0, 40)
        r = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        p.setPen(Qt.NoPen)
        p.setBrush(_mix(off, ACCENT, self.color_))
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        # капля: в середине пути и при нажатии бегунок шире
        t = self.pos_
        d = r.height() - 6
        stretch = max(0.0, 4 * t * (1 - t)) * 9 + self.press * 6
        w = d + stretch
        lo, hi = r.left() + 3, r.right() - 3 - w
        x = lo + (hi - lo) * t
        x = min(max(x, lo - 2), hi + 2)  # перелёт — чуть-чуть за край, как пружина
        knob = QRectF(x, r.top() + 3, w, d)
        p.setBrush(QColor(0, 0, 0, 45))  # тень бегунка
        p.drawRoundedRect(knob.translated(0, 1.2), d / 2, d / 2)
        p.setBrush(QColor("white"))
        p.drawRoundedRect(knob, d / 2, d / 2)


class TitleButton(QAbstractButton):
    """Круглая стеклянная кнопка окна: ✕ (закрыть), – (свернуть), жучок («Сообщить о баге»), сердечко («Поддержать автора»)."""

    def __init__(self, kind="close", text=""):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.kind = kind
        self.label = text  # с надписью кнопка — капсула: значок слева, текст справа
        self.active = False  # открыт её раздел (шестерёнка — «Настройки») — кнопка синяя
        f = QFont("Segoe UI")
        f.setPixelSize(13)
        self.setFont(f)
        self.setFixedSize(32 + (int(QFontMetricsF(f).horizontalAdvance(text)) + 12 if text else 0), 32)
        self.setAttribute(Qt.WA_Hover)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        dark = bool(self.window().dark)
        hover = self.underMouse()
        p.setPen(QPen(QColor(255, 255, 255, 60 if dark else 170), 1))
        p.setBrush(QColor(255, 255, 255, (45 if hover else 25) if dark else (190 if hover else 130)))
        if self.active:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(skins.ACCENT).lighter(112 if hover else 100))
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.drawRoundedRect(r, 15.5, 15.5)
        if not self.active:
            pill = QPainterPath()
            pill.addRoundedRect(r, 15.5, 15.5)
            skins.bevel(p, pill, r, dark, 0.45)
        p.setPen(QPen(QColor("white" if self.active else "#f5f6fb" if dark else "#2a2c33"), 1.6, Qt.SolidLine,
                      Qt.RoundCap))
        if self.label:
            p.drawText(QRectF(30, 0, self.width() - 38, 31), Qt.AlignVCenter | Qt.AlignLeft, self.label)
        c, s = QPointF(16, 16), 4.5
        if self.kind == "min":
            p.drawLine(c + QPointF(-s, 0), c + QPointF(s, 0))
        elif self.kind == "max":  # развернуть: квадрат; окно уже развёрнуто — два квадрата (вернуть как было)
            p.setPen(QPen(p.pen().color(), 1.4, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            if self.window().isMaximized():
                p.drawRoundedRect(QRectF(11.5, 13.5, 7.5, 7.5), 1.5, 1.5)
                p.drawPolyline([QPointF(14, 13.5), QPointF(14, 11), QPointF(21, 11), QPointF(21, 18), QPointF(19, 18)])
            else:
                p.drawRoundedRect(QRectF(11.5, 11.5, 9, 9), 1.8, 1.8)
        elif self.kind == "bug":  # жучок: тельце, голова, усики и по три лапки с боков
            p.setPen(QPen(p.pen().color(), 1.4, Qt.SolidLine, Qt.RoundCap))
            p.drawEllipse(QRectF(12.2, 13.2, 7.6, 9.4))
            p.drawLine(QPointF(16, 13.6), QPointF(16, 22.2))
            p.drawEllipse(QRectF(14, 9.6, 4, 3.6))
            p.drawLine(QPointF(14.8, 10), QPointF(13.2, 8))
            p.drawLine(QPointF(17.2, 10), QPointF(18.8, 8))
            for y, d in ((15, -1.2), (18, 0), (21, 1.2)):
                p.drawLine(QPointF(12.2, y), QPointF(9.4, y + d))
                p.drawLine(QPointF(19.8, y), QPointF(22.6, y + d))
        elif self.kind == "gear":  # шестерёнка — «Настройки»: зубцы по кругу и кольцо внутри
            p.setPen(QPen(p.pen().color(), 1.5, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            gear = QPainterPath()
            import math
            teeth, r_out, r_in = 8, 8.2, 6.3
            for i in range(teeth * 4):
                a = (i / (teeth * 4)) * 2 * math.pi - math.pi / 2
                r = r_out if i % 4 in (1, 2) else r_in
                pt = QPointF(16 + r * math.cos(a), 16 + r * math.sin(a))
                gear.moveTo(pt) if i == 0 else gear.lineTo(pt)
            gear.closeSubpath()
            p.drawPath(gear)
            p.drawEllipse(c, 2.6, 2.6)
        elif self.kind == "heart":  # сердечко — «Поддержать автора»
            heart = QPainterPath()
            heart.moveTo(16, 22.6)
            heart.cubicTo(9.2, 17.8, 8.6, 13.6, 10.6, 11.4)
            heart.cubicTo(12.4, 9.5, 15.0, 10.0, 16, 12.2)
            heart.cubicTo(17.0, 10.0, 19.6, 9.5, 21.4, 11.4)
            heart.cubicTo(23.4, 13.6, 22.8, 17.8, 16, 22.6)
            p.setPen(QPen(QColor("#ff5c7a"), 1.5, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            p.setBrush(QColor(255, 92, 122, 150 if hover else 70))
            p.drawPath(heart)
        else:
            p.drawLine(c + QPointF(-s, -s), c + QPointF(s, s))
            p.drawLine(c + QPointF(-s, s), c + QPointF(s, -s))


class WarnChip(QWidget):
    """Плашка-предупреждение: значок-треугольник и текст. Цвет свой, янтарный (strong — оранжево-красный):
    тема оформления и своя тема его не перекрашивают — предупреждение должно выглядеть предупреждением."""

    AMBER, HOT = QColor("#FFB020"), QColor("#FF6B3D")

    def __init__(self, text):
        super().__init__()
        f = QFont("Segoe UI Semibold")
        f.setPixelSize(12)
        self.setFont(f)
        self.strong = False
        self.set_text(text)

    def set_text(self, text, strong=False):
        self.text, self.strong = text, strong
        self.setFixedSize(int(QFontMetricsF(self.font()).horizontalAdvance(text)) + 44, 26)
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        dark = bool(getattr(self.window(), "dark", True))
        col = QColor(self.HOT if self.strong else self.AMBER)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        bg = QColor(col)
        bg.setAlpha(46 if dark else 38)
        edge = QColor(col)
        edge.setAlpha(150)
        p.setPen(QPen(edge, 1))
        p.setBrush(bg)
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        # треугольник с восклицательным знаком
        cx, cy = 16.0, r.center().y() + 0.5
        tri = QPainterPath()
        tri.moveTo(cx, cy - 6.5)
        tri.lineTo(cx + 7, cy + 5.5)
        tri.lineTo(cx - 7, cy + 5.5)
        tri.closeSubpath()
        p.setPen(Qt.NoPen)
        p.setBrush(col)
        p.drawPath(tri)
        p.setPen(QPen(QColor("#1b1c22"), 1.6, Qt.SolidLine, Qt.RoundCap))
        p.drawLine(QPointF(cx, cy - 2.6), QPointF(cx, cy + 1.2))
        p.drawPoint(QPointF(cx, cy + 3.6))
        ink = col.lighter(125) if dark else col.darker(150)
        p.setPen(ink)
        p.drawText(QRectF(29, 0, self.width() - 34, self.height()), Qt.AlignVCenter | Qt.AlignLeft, self.text)


def ctl_colors(dark, hover=False):
    """Обводка и заливка кнопок-капсул и переключателей. В светлом окне — лёгкий серый, как в ColorOS: белые
    кнопки на белых панелях не было видно («каталог проверь», 08.12.2026)."""
    if dark:
        return QColor(255, 255, 255, 60), QColor(255, 255, 255, 45 if hover else 25)
    return QColor(20, 24, 40, 22), QColor(20, 24, 40, 22 if hover else 12)


# светлое окно каталога: серый фон, белые панели, серые поля — как в светлой ColorOS
LIGHT_EXTRA = """
QFrame#card {{ background: rgba(255,255,255,228); border: 1px solid rgba(255,255,255,255); }}
QFrame#card:hover {{ background: rgba(255,255,255,238); }}
QFrame#tile {{ background: rgba(20,24,40,10); border: 1px solid rgba(20,24,40,12); }}
QLineEdit {{ background: rgba(20,24,40,14); }}
QSlider::groove:horizontal {{ height: 4px; background: rgba(20,24,40,30); border-radius: 2px; }}
QSlider::sub-page:horizontal {{ background: {accent}; border-radius: 2px; }}
QSlider::handle:horizontal {{ width: 16px; height: 16px; margin: -6px 0; border-radius: 8px; background: white;
                             border: 1px solid rgba(20,24,40,40); }}
"""


class PillButton(QAbstractButton):
    """Стеклянная кнопка-капсула с текстом."""

    def __init__(self, text, accent=False):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.accent = accent  # синяя (как выбранный вариант) — заметная: «Установить обновление»
        self.setText(text)
        self.setAttribute(Qt.WA_Hover)
        self.setFixedHeight(32)
        self.setMinimumWidth(QFontMetricsF(self.font()).horizontalAdvance(text) + 36)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        if self.accent:
            r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(ACCENT).lighter(112 if self.underMouse() else 100) if self.isEnabled()
                       else QColor(47, 107, 255, 120))
            p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
            p.setPen(QColor("#ffffff"))
            p.drawText(r, Qt.AlignCenter, self.text())
            return
        dark = bool(self.window().dark)
        hover = self.underMouse()
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        pen, brush = ctl_colors(dark, hover)
        p.setPen(QPen(pen, 1))
        p.setBrush(brush)
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        pill = QPainterPath()
        pill.addRoundedRect(r, r.height() / 2, r.height() / 2)
        skins.bevel(p, pill, r, dark, 0.45)
        color = QColor("#f5f6fb" if dark else "#2a2c33")
        if self.text() == "set":  # набор: четыре квадратика крестом (2 × 2), сколько в наборе — точкой-числом
            c, s, g = r.center(), 5.2, 2.2
            p.setPen(Qt.NoPen)
            p.setBrush(color)
            for dx in (-1, 1):
                for dy in (-1, 1):
                    x = c.x() + (g / 2 if dx > 0 else -g / 2 - s)
                    y = c.y() + (g / 2 if dy > 0 else -g / 2 - s)
                    p.drawRoundedRect(QRectF(x, y, s, s), 1.6, 1.6)
            n = getattr(self, "badge", 0)
            if n > 1:
                b = QRectF(r.right() - 13, r.top() - 3, 16, 16)
                p.setBrush(QColor(ACCENT))
                p.setPen(QPen(QColor(0, 0, 0, 60), 1))
                p.drawEllipse(b)
                f = QFont("Segoe UI")
                f.setPixelSize(10)
                f.setWeight(QFont.DemiBold)
                p.setFont(f)
                p.setPen(QColor("white"))
                p.drawText(b, Qt.AlignCenter, str(n))
            return
        if self.text() in ("+", "×"):  # значок линиями, ровно по центру (шрифтом «+» съезжал вниз)
            c, k = r.center(), 5.5
            p.setPen(QPen(color, 1.8, Qt.SolidLine, Qt.RoundCap))
            if self.text() == "+":
                p.drawLine(QPointF(c.x() - k, c.y()), QPointF(c.x() + k, c.y()))
                p.drawLine(QPointF(c.x(), c.y() - k), QPointF(c.x(), c.y() + k))
            else:
                k *= 0.78
                p.drawLine(QPointF(c.x() - k, c.y() - k), QPointF(c.x() + k, c.y() + k))
                p.drawLine(QPointF(c.x() - k, c.y() + k), QPointF(c.x() + k, c.y() - k))
            return
        p.setPen(color)
        p.drawText(r, Qt.AlignCenter, self.text())


class Segmented(QWidget):
    """Капсула с вариантами (как переключатель в iOS/ColorOS): выбранный — синим. changed(имя варианта)."""

    changed = Signal(str)

    def __init__(self, options, current):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.options = options  # [(имя, подпись)]
        self.current = current
        self.setAttribute(Qt.WA_Hover)
        self.setMouseTracking(True)
        fm = QFontMetricsF(self.font())
        self.cell = max(fm.horizontalAdvance(t) for _, t in options) + 26
        self.setFixedSize(int(self.cell * len(options)) + 4, 32)
        # плашка выбора — капля жидкости: два края на своих пружинах. Передний край убегает быстрее, задний
        # догоняет — капля вытягивается, сплющивается и с лёгким перелётом собирается на новом месте
        i = self.index(current)
        self.edges = [2 + i * self.cell, 2 + (i + 1) * self.cell]   # левый, правый край
        self.speed = [0.0, 0.0]
        self.goal = list(self.edges)
        self.stiff = [520.0, 520.0]
        self.tick = QTimer(self, interval=frame_ms(), timeout=self.step, timerType=Qt.PreciseTimer)
        self.last = 0.0

    def index(self, name):
        return next((i for i, (n, _) in enumerate(self.options) if n == name), 0)

    def move_to(self, name, animate=True):
        if not any(n == name for n, _ in self.options):
            self.update()  # капля прячется (см. paintEvent); вернётся с места, где была
            return
        i = self.index(name)
        goal = [2 + i * self.cell, 2 + (i + 1) * self.cell]
        if not animate or not self.isVisible():
            self.edges, self.speed, self.goal = list(goal), [0.0, 0.0], goal
            self.tick.stop()
            self.update()
            return
        if goal == self.goal:  # уже там (или едет туда) — ничего не начинать
            return
        right = goal[0] > self.goal[0]
        # ведущий край (по ходу движения) — жёсткая пружина, хвост — мягкая: так капля тянется
        self.stiff = [260.0, 700.0] if right else [700.0, 260.0]
        self.goal = goal
        self.last = time.perf_counter()
        if not self.tick.isActive():
            self.tick.start()

    def step(self):
        now = time.perf_counter()
        dt = min(1 / 30, now - self.last)
        self.last = now
        moving = False
        for k in (0, 1):
            w = self.stiff[k] ** 0.5
            zeta = 0.62  # чуть меньше 1 — с перелётом, «пружинит»
            # несколько мелких шагов — пружина устойчива при любом dt
            for _ in range(4):
                h = dt / 4
                acc = -self.stiff[k] * (self.edges[k] - self.goal[k]) - 2 * zeta * w * self.speed[k]
                self.speed[k] += acc * h
                self.edges[k] += self.speed[k] * h
            if abs(self.edges[k] - self.goal[k]) > 0.05 or abs(self.speed[k]) > 0.5:
                moving = True
        if not moving:
            self.edges, self.speed = list(self.goal), [0.0, 0.0]
            self.tick.stop()
        self.update()

    def set_quiet(self, name):
        self.current = name
        self.move_to(name, animate=self.isVisible())

    def showEvent(self, event):
        super().showEvent(event)
        self.move_to(self.current, animate=False)

    def mouseReleaseEvent(self, event):
        i = int((event.position().x() - 2) // self.cell)
        if 0 <= i < len(self.options) and self.options[i][0] != self.current:
            self.current = self.options[i][0]
            self.move_to(self.current)
            self.changed.emit(self.current)

    def mouseMoveEvent(self, event):
        self.update()

    def leaveEvent(self, event):
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        if not self.isEnabled():
            p.setOpacity(0.4)
        dark = bool(self.window().dark)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        pen, brush = ctl_colors(dark)
        p.setPen(QPen(pen, 1))
        p.setBrush(brush)
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        pill = QPainterPath()
        pill.addRoundedRect(r, r.height() / 2, r.height() / 2)
        skins.bevel(p, pill, r, dark, 0.45)
        # курсор — по настоящему положению: underMouse залипал, если мышь ушла, пока сверху было чужое окно
        # («Ножницы»), — и под каплей светились два варианта сразу
        mouse = self.mapFromGlobal(QCursor.pos())
        mouse = mouse if self.rect().contains(mouse) else None
        full_h = r.height() - 4
        cells = [QRectF(2 + i * self.cell, 2, self.cell, full_h) for i in range(len(self.options))]
        for i, cell in enumerate(cells):  # наведение — мягкая подсветка под мышью
            if mouse is not None and cell.contains(QPointF(mouse)) and self.options[i][0] != self.current:
                p.setPen(Qt.NoPen)
                p.setBrush(QColor(255, 255, 255, 30 if dark else 120))
                p.drawRoundedRect(cell, cell.height() / 2, cell.height() / 2)
        if not any(n == self.current for n, _ in self.options):  # выбрано то, чего тут нет («Настройки»)
            p.setPen(QColor("#f5f6fb" if dark else "#2a2c33"))
            for cell, (_, text) in zip(cells, self.options):
                p.drawText(cell, Qt.AlignCenter, text)
            return
        # капля: вытянулась — сплющивается по высоте (объём сохраняется), чуть светлее в движении
        left, right = self.edges
        # у стенки капсулы капля не вылезает, а упирается и сжимается, как жидкость
        left, right = max(2.0, left), min(self.width() - 2.0, right)
        if right - left < full_h:
            left = min(left, self.width() - 2.0 - full_h)
            right = max(right, left + full_h)
        width = max(full_h, right - left)
        stretch = max(0.0, width / self.cell - 1)
        h = full_h * max(0.72, 1 - 0.22 * stretch)
        drop = QRectF(left, 2 + (full_h - h) / 2, width, h)
        path = QPainterPath()
        path.addRoundedRect(drop, h / 2, h / 2)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(skins.ACCENT).lighter(100 + int(min(1.0, stretch) * 18)))
        p.drawPath(path)
        # текст: обычный везде, белый — ровно там, где сейчас капля (перетекает с буквы на букву)
        p.setPen(QColor("#f5f6fb" if dark else "#2a2c33"))
        for cell, (_, text) in zip(cells, self.options):
            p.drawText(cell, Qt.AlignCenter, text)
        p.setClipPath(path)
        p.setPen(QColor("white"))
        for cell, (_, text) in zip(cells, self.options):
            p.drawText(cell, Qt.AlignCenter, text)


@lru_cache(maxsize=8)
def _scene(w, h, dark, colors=None):
    """Фон превью: мягкий градиент с цветными пятнами (как обои), чтобы было видно стекло.
    Считает Rust-модуль (liquid_glass.scene, ~4 мс вместо 70–150), без него — numpy ниже.
    colors — три цвета пятен (0..1) вместо обычных: сцена галереи берёт их из темы оформления."""
    rust = getattr(glass, "_rust", None)
    if rust is not None and hasattr(rust, "scene") and colors is None:
        try:
            return rust.scene(w, h, bool(dark))
        except Exception as err:
            applog.error("main._scene: Rust", err)
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    u, v = x / w, y / h
    if dark:
        img = np.dstack([0.10 + 0.12 * v, 0.10 + 0.06 * u, 0.20 + 0.10 * (1 - u)])
        blobs = [(0.18, 0.30, (0.95, 0.42, 0.30)), (0.80, 0.25, (0.30, 0.55, 1.0)), (0.55, 0.85, (0.75, 0.35, 0.95))]
    else:
        img = np.dstack([0.93 - 0.08 * v, 0.88 + 0.06 * u, 0.92 + 0.05 * v])
        blobs = [(0.15, 0.25, (1.0, 0.55, 0.42)), (0.85, 0.30, (0.35, 0.70, 1.0)), (0.55, 0.90, (0.98, 0.80, 0.30))]
    if colors is not None:
        blobs = [(bx, by, c) for (bx, by, _), c in zip(blobs, colors)]
    for bx, by, color in blobs:
        a = np.exp(-(((u - bx) / 0.22) ** 2 + ((v - by) / 0.30) ** 2))[..., None]
        img = img * (1 - a * 0.85) + np.array(color, np.float32) * a * 0.85
    return np.clip(img * 255, 0, 255).astype(np.uint8)


class FlowGrid(QWidget):
    """Сетка карточек одного размера на всю ширину: колонок — сколько влезает, лишнее место делится
    поровну между колонками (справа не остаётся пустоты). Раскладка пересчитывается при смене ширины."""

    def __init__(self, cell_w, cell_h, gap, right=0):
        super().__init__()
        self.cell_w, self.cell_h, self.gap, self.right = cell_w, cell_h, gap, right
        self.items = []
        self._laid = None

    def add(self, w, index=None):
        w.setParent(self)
        self.items.insert(len(self.items) if index is None else index, w)
        self._laid = None
        self.relayout()

    def reorder(self, items, animate=True):
        """Новый порядок карточек (сортировка): каждая плавно переезжает на своё новое место."""
        old = {w: w.pos() for w in self.items}
        self.items = list(items)
        self._laid = None
        self.relayout()
        if not animate:
            return
        self._anims = []
        for w in self.items:
            new = w.pos()
            if w in old and old[w] != new:
                w.move(old[w])
                a = QPropertyAnimation(w, b"pos", self, duration=380, startValue=old[w], endValue=new,
                                       easingCurve=QEasingCurve.OutCubic)
                a.start()
                self._anims.append(a)

    def remove(self, w):
        if w in self.items:
            self.items.remove(w)
            w.hide()
            self._laid = None
            self.relayout()

    def columns(self, width):
        return max(1, (width + self.gap) // (self.cell_w + self.gap))

    def relayout(self):
        width = max(self.cell_w, self.width() - self.right)
        cols = self.columns(width)
        key = (width, cols, len(self.items))
        if key == self._laid:
            return
        self._laid = key
        step_x = (width - self.cell_w) / (cols - 1) if cols > 1 else 0
        for i, w in enumerate(self.items):
            r, c = divmod(i, cols)
            w.move(round(c * step_x), r * (self.cell_h + self.gap))
            w.show()
        rows = (len(self.items) + cols - 1) // cols
        self.setMinimumHeight(max(0, rows * (self.cell_h + self.gap) - self.gap))

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self.relayout()


SHOTS = os.path.join(ROOT, "preview_cache")  # готовые снимки превью каталога (у каждого — свои, не публикуются)
SHOT_AFTER = 6.0 # сколько секунд копия живёт до снимка: погода, музыка и нагрузка успевают подгрузиться


class Preview(QWidget):
    """Превью в каталоге — готовый снимок виджета (картинка в preview_cache), а не живая копия.
    Снимка нет (первый раз, поменяли настройки виджета, тему стекла или язык) — на несколько секунд создаётся
    скрытая копия виджета на красивом фоне с настоящим стеклом; пока она живёт, превью обновляется,
    потом последний кадр сохраняется, копия удаляется. Дальше — только картинка: ни таймеров, ни памяти."""

    W, H = 222, 112
    CAP = 0.8  # крупнее не растягивать (у большого превью на сцене — 1)

    def __init__(self, cls):
        super().__init__()
        self.setFixedSize(self.W, self.H)
        self.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.cls = cls
        self.copy = None
        self.key = None
        self.pix = None
        self.bg = None
        self.shown = None  # имя снимка, который сейчас показан
        self.copy_name = None  # для какого снимка живёт копия

    def shot_name(self, dark):
        """Имя снимка: виджет, тема окна, тема стекла, язык, чёткость экрана и «отпечаток» настроек виджета
        и стекла — поменялось что-то из этого, снимок нужен новый."""
        cfg = config.section(self.cls.key)
        app = config.section("app")
        data = {k: v for k, v in cfg.items() if k not in ("x", "y", "visible", "theme")}
        data["_glass"] = [app.get(k) for k in ("fill", "blur", "haze", "acrylic")]
        sig = hashlib.md5(json.dumps(data, sort_keys=True, default=str, ensure_ascii=False).encode()).hexdigest()[:10]
        theme = "".join(ch for ch in str(skins.current_id()) if ch.isalnum())[:24]
        return f"{self.cls.key}_{'d' if dark else 'l'}_{theme}_{LANG}_{self.devicePixelRatioF():g}_{sig}.png"

    def ready(self):
        """Дёшево обновить: снимок уже показан (или копия живёт). Нет — создавать копию дорого (20–350 мс)."""
        if self.copy is not None:
            return True
        try:
            return self.shown == self.shot_name(bool(self.window().dark))
        except Exception:
            return False

    def refresh(self, dark):
        name = self.shot_name(dark)
        if self.copy is None:
            if self.shown == name:
                return  # готовый снимок уже на месте
            path = os.path.join(SHOTS, name)
            if os.path.isfile(path):
                pix = QPixmap(path)
                if not pix.isNull():
                    pix.setDevicePixelRatio(self.devicePixelRatioF())
                    self.final, self.shown = pix, name
                    self.update()
                    return
        elif self.copy_name != name:  # пока копия жила, поменяли настройки — снимать с нуля
            self.release()
        if self.copy is None:
            self.born, self.copy_name = time.monotonic(), name
            try:
                self.copy = self.cls()
            except Exception as err:
                if not hasattr(self.cls, "mod_info"):
                    raise
                import mods  # мод не создаётся — без превью, причина видна на вкладке «Моды»
                mods.errors[self.cls.mod_info["id"]] = f"не создаётся: {err}"
                applog.error(f"main.Preview {self.cls.key}", err)
                self.shown = name
                return
            self.copy.preview = True  # превью — всегда обычного размера (настройка «Размер» — у самого виджета)
            if self.copy.base:
                QWidget.setFixedSize(self.copy, *self.copy.base)
        w = self.copy
        w.sync_preview()
        if w.layout():  # у метеочасов раскладки нет — они рисуются сами
            w.layout().activate()
            w.adjustSize()
        if (w.width(), w.height(), dark, skins.version) != self.key:  # тема — стекло превью пересчитать
            self._build(dark)
            self.key = (w.width(), w.height(), dark, skins.version)  # после удачной сборки: упала — соберём ещё раз
        self.pix = w.grab()
        self.card_wh = (w.card().width(), w.card().height())  # для плитки «Размер» в галерее
        # куда класть снимок — запоминаем: после release() копии нет, а последний кадр каталог показывает
        self.dst = QRectF(self.ox * self.s, self.oy * self.s, w.width() * self.s, w.height() * self.s)
        self.compose()
        self.update()
        if time.monotonic() - self.born >= SHOT_AFTER and self.final is not None:
            self.save_shot(name)

    def save_shot(self, name):
        """Последний кадр — в файл, старые снимки этого виджета в той же теме окна — долой, копию — долой."""
        try:
            os.makedirs(SHOTS, exist_ok=True)
            prefix = f"{self.cls.key}_{name[len(self.cls.key) + 1]}_"
            for old in os.listdir(SHOTS):
                if old.startswith(prefix) and old != name:
                    try:
                        os.remove(os.path.join(SHOTS, old))
                    except OSError:
                        pass
            self.final.save(os.path.join(SHOTS, name), "PNG")
        except OSError as err:  # папка только для чтения — не беда, просто снимем в следующий раз
            applog.line(f"превью: снимок {self.cls.key} не сохранён ({err})")
        self.shown = name
        self.release()

    def compose(self):
        """Фон + уменьшенный снимок, скруглённые — одной картинкой: прокрутка каталога рисует превью каждый кадр,
        а сглаженное уменьшение снимка — дорогое; делаем его раз на обновление (раз в 2 с), а не на кадр."""
        if self.bg is None:
            self.final = None
            return
        dpr = self.devicePixelRatioF()
        pix = QPixmap(int(self.W * dpr), int(self.H * dpr))
        pix.setDevicePixelRatio(dpr)
        pix.fill(Qt.transparent)
        p = QPainter(pix)
        p.setRenderHints(QPainter.Antialiasing | QPainter.SmoothPixmapTransform)
        path = QPainterPath()
        path.addRoundedRect(QRectF(0, 0, self.W, self.H), 14, 14)
        p.setClipPath(path)
        p.drawImage(QRectF(0, 0, self.W, self.H), self.bg)
        if self.pix is not None and getattr(self, "dst", None) is not None:
            p.drawPixmap(self.dst, self.pix, QRectF(self.pix.rect()))
        p.end()
        self.final = pix

    def scene_colors(self):
        """Цвета пятен фона (переопределяется): у карточек — обычные."""
        return None

    def release(self):
        """Каталог закрыли: копия виджета не нужна. Она — целый виджет со своими таймерами, запросами
        погоды и стеклом; 25 таких копий, оставленных жить, — десятки МБ и лишняя работа в фоне.
        Последний кадр (pix, bg) остаётся — при открытии каталог сразу его покажет и обновит."""
        if self.copy is not None:
            self.copy.deleteLater()
            self.copy = None
            self.key = None
            self.copy_name = None

    def _build(self, dark):
        """Стекло копии — из фона превью (масштаб: виджет целиком влезает в карточку)."""
        w = self.copy
        self.s = s = min((self.W - 10) / w.width(), (self.H - 6) / w.height(), self.CAP)
        BW, BH = int(self.W / s) + 1, int(self.H / s) + 1
        scene = _scene(BW, BH, dark, self.scene_colors())
        self.ox, self.oy = (BW - w.width()) / 2, (BH - w.height()) / 2
        card = w.card()
        src = glass._crop(scene, int(self.ox) + card.x() - glass.PAD, int(self.oy) + card.y() - glass.PAD,
                          card.width() + 2 * glass.PAD, card.height() + 2 * glass.PAD)
        app = config.section("app")
        w.glass_img, d = glass.render(src, card.width(), card.height(), RADIUS, "dark" if dark else "light",
                                      app.get("fill"), *skins.glass_params(app.get("blur"), app.get("haze")))
        w.shadow_img = glass.render_shadow(card.width(), card.height(), RADIUS, SHADOW, d)
        w.set_dark(d)
        rgba = np.dstack([scene, np.full(scene.shape[:2], 255, np.uint8)])
        self.bg = glass.to_image(rgba).scaled(self.W, self.H, Qt.IgnoreAspectRatio, Qt.SmoothTransformation)

    def paintEvent(self, event):
        if getattr(self, "final", None) is None:
            self.compose()
            if self.final is None:
                return
        p = QPainter(self)
        p.drawPixmap(0, 0, self.final)
        p.end()


def css_color(text):
    """«rgba(255,255,255,20)» / «#rrggbb» из glass.THEMES -> QColor."""
    text = text.strip()
    if text.startswith("rgba("):
        r, g, b, a = (int(float(v)) for v in text[5:-1].split(","))
        return QColor(r, g, b, a)
    return QColor(text)


class CardText(QWidget):
    """Значок, название и описание карточки каталога (две строки, лишнее — многоточием; целиком — в подсказке).
    Рисуется один раз в картинку под ширину и тему — при прокрутке только копируется."""

    def __init__(self, icon, title, text, badge=None):
        super().__init__()
        self.icon, self.title, self.text = icon, title, text
        self.badge = badge  # пометка после названия (виджет из мода — «мод»)
        self.name_font = QFont("Segoe UI")
        self.name_font.setPixelSize(15)
        self.name_font.setWeight(QFont.DemiBold)
        self.desc_font = QFont("Segoe UI")
        self.desc_font.setPixelSize(12)
        self.line = QFontMetricsF(self.desc_font).lineSpacing()
        self.setFixedHeight(22 + 1 + int(self.line * 2) + 2)
        self.setToolTip(text)
        self._key, self._pix = None, None

    def set_text(self, text):
        if text != self.text:
            self.text = text
            self.setToolTip(text)
            self._key = None
            self.update()

    def paintEvent(self, event):
        dark = bool(self.window().dark)
        dpr = self.devicePixelRatioF()
        key = (self.width(), dark, dpr)
        if key != self._key:
            self._key = key
            pix = QPixmap(int(self.width() * dpr), int(self.height() * dpr))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            p = QPainter(pix)
            p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
            th = glass.CATALOG_THEMES[dark]
            p.drawPixmap(QRectF(0, 0, 22, 22), self.icon, QRectF(self.icon.rect()))
            p.setFont(self.name_font)
            p.setPen(QColor(th["fg"]))
            p.drawText(QRectF(30, 0, self.width() - 30, 22), Qt.AlignLeft | Qt.AlignVCenter, self.title)
            if self.badge:  # пометка «мод»: маленькая плашка цвета темы сразу после названия
                bf = QFont("Segoe UI")
                bf.setPixelSize(10)
                bf.setWeight(QFont.Bold)
                bx = 30 + QFontMetricsF(self.name_font).horizontalAdvance(self.title) + 7
                bw = QFontMetricsF(bf).horizontalAdvance(self.badge) + 12
                if bx + bw <= self.width():
                    acc = QColor(skins.ACCENT)
                    acc.setAlpha(60 if dark else 45)
                    p.setPen(Qt.NoPen)
                    p.setBrush(acc)
                    p.drawRoundedRect(QRectF(bx, 4, bw, 15), 7.5, 7.5)
                    p.setFont(bf)
                    p.setPen(QColor(skins.ACCENT).lighter(150) if dark else QColor(skins.ACCENT).darker(130))
                    p.drawText(QRectF(bx, 4, bw, 15), Qt.AlignCenter, self.badge)
            p.setFont(self.desc_font)
            p.setPen(QColor(th["dim"]))
            fm, width = QFontMetricsF(self.desc_font), self.width()
            words, first = self.text.split(), ""
            while words and fm.horizontalAdvance((first + " " + words[0]).strip()) <= width:
                first = (first + " " + words.pop(0)).strip()
            if not first and words:  # одно слово шире строки
                first = words.pop(0)
            y = 23
            p.drawText(QRectF(0, y, width, self.line), Qt.AlignLeft | Qt.AlignVCenter, first)
            if words:
                p.drawText(QRectF(0, y + self.line, width, self.line), Qt.AlignLeft | Qt.AlignVCenter,
                           fm.elidedText(" ".join(words), Qt.ElideRight, width))
            p.end()
            self._pix = pix
        p = QPainter(self)
        p.drawPixmap(0, 0, self._pix)
        p.end()


class Card(QFrame):
    """Карточка виджета: живое превью, название, описание, тумблер. Клик по карточке — тоже переключает."""

    def __init__(self, cls, on_click, on_more=None, on_remove=None):
        # фон рисуется сам (paintEvent), а не стилем QFrame#card: стиль со скруглением — самое дорогое
        # в кадре прокрутки
        super().__init__(objectName="tile", cursor=Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover)
        self.on_click = on_click
        self._bg_key, self._bg = None, None
        lay = QVBoxLayout(self)
        lay.setContentsMargins(10, 10, 14, 12)
        lay.setSpacing(10)
        self.preview = Preview(cls)
        lay.addWidget(self.preview, alignment=Qt.AlignHCenter)
        row = QHBoxLayout()
        row.setContentsMargins(6, 0, 0, 0)
        # значок, название и описание — одна готовая картинка (CardText), а не QLabel'ы со стилем:
        # при прокрутке каталога каждый кадр перерисовывает ~20 видимых карточек, по 0.7 мс каждая было
        self.text = CardText(icons.app_icon(cls.copy_of or cls.key, 22), cls.title, cls.description,
                             tr("мод") if getattr(cls, "mod_info", None) else None)
        row.addWidget(self.text, 1)
        if on_remove is not None:  # копия фото / гифки — убрать совсем
            gone = PillButton("×")
            gone.setFixedSize(32, 32)
            gone.setToolTip(tr("Удалить этот виджет"))
            gone.clicked.connect(lambda: on_remove())
            row.addWidget(gone, alignment=Qt.AlignVCenter)
        self.set_btn = None
        if on_more is not None:  # фото и гифки — набор: окно со всеми такими виджетами, там же «Добавить»
            more = self.set_btn = PillButton("set")
            more.setFixedSize(32, 32)
            more.setToolTip(tr("Набор: все такие виджеты, добавить ещё один"))
            more.clicked.connect(lambda: on_more())
            row.addWidget(more, alignment=Qt.AlignVCenter)
        self.switch = Switch()
        self.switch.setToolTip(tr("Включить или выключить этот виджет на рабочем столе"))
        self.switch.clicked.connect(lambda: on_click())  # clicked передаёт bool — его не пускаем дальше
        row.addWidget(self.switch, alignment=Qt.AlignVCenter)
        lay.addLayout(row)

    def enterEvent(self, event):
        self.update()

    def leaveEvent(self, event):
        self.update()

    def paintEvent(self, event):
        """Фон карточки — как был стилем (заливка, тонкая кромка, скругление 20), но готовой картинкой."""
        dark = bool(self.window().dark)
        hover = self.underMouse()
        dpr = self.devicePixelRatioF()
        key = (self.size().toTuple(), dark, hover, dpr)
        if key != self._bg_key:
            self._bg_key = key
            th = glass.CATALOG_THEMES[dark]
            pix = QPixmap(int(self.width() * dpr), int(self.height() * dpr))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            p = QPainter(pix)
            p.setRenderHint(QPainter.Antialiasing)
            p.setPen(QPen(css_color(th["cardline"]), 1))
            p.setBrush(css_color(th["cardhover" if hover else "card"]))
            r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
            p.drawRoundedRect(r, 20, 20)
            path = QPainterPath()
            path.addRoundedRect(r, 20, 20)
            skins.bevel(p, path, r, dark, 0.8)
            p.end()
            self._bg = pix
        p = QPainter(self)
        p.drawPixmap(0, 0, self._bg)
        p.end()

    def mousePressEvent(self, event):
        event.accept()  # не таскать окно за карточку

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton and self.rect().contains(event.position().toPoint()):
            self.switch.toggle()
            self.on_click()


# ---------- раздел «Виджеты»: галерея как на телефоне (08.12.2026, набросок «Б») ----------
# Слева список по группам, по центру — выбранный виджет крупно, справа — его настройки (то, что раньше было
# только в меню по правому клику), внизу — что сейчас на рабочем столе. Старые карточки (Card) живут скрытыми:
# на них держатся переключатели, счётчики фото/гифок и моды — вся прежняя логика включения не менялась.

GROUPS = (
    ("Время", ("meteoclock", "analog", "clock", "worldclock", "calendar", "progress", "countdown", "timer",
               "stopwatch", "sun", "moon")),
    ("Музыка", ("player", "lyrics", "visualizer", "volume")),
    ("Погода", ("weather", "air")),
    ("Система", ("system", "processes", "network", "gpu", "ping", "claude", "clipboard", "calc",
                 "currency", "quick", "tools")),
    ("Дела и здоровье", ("water", "habits", "todo", "notes", "focus", "breathe", "dice")),
    ("Фото и папки", ("photo", "gif", "folder")),
)


def widget_groups():
    """[(название группы, [классы])] — по GROUPS; виджеты модов — в «Моды», незнакомые — в «Другое»."""
    by_key = {c.key: c for c in widgets.ALL}
    out, seen = [], set()
    for name, keys in GROUPS:
        items = [by_key[k] for k in keys if k in by_key]
        seen.update(c.key for c in items)
        if items:
            out.append((tr(name), items))
    mods_ = [c for c in widgets.ALL if c.key not in seen and getattr(c, "mod_info", None)]
    rest = [c for c in widgets.ALL if c.key not in seen and not getattr(c, "mod_info", None)]
    if mods_:
        out.append((tr("Моды"), mods_))
    if rest:
        out.append((tr("Другое"), rest))
    return out


class WidgetRow(QAbstractButton):
    """Строка списка: значок в плитке, название и под ним коротко описание; справа — плашка «на столе».
    Выбранная — подсвечена. (Одна строка с названием выглядела пусто — «слишком пусто», 08.12.2026.)"""

    def __init__(self, cls):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.cls = cls
        self.on = False
        self.selected = False
        self.icon_pix = icons.app_icon(cls.copy_of or cls.key, 28)
        self.setFixedHeight(52)
        self.setAttribute(Qt.WA_Hover)
        self.setToolTip(cls.description)
        self.f_title = QFont("Segoe UI")
        self.f_title.setPixelSize(14)
        self.f_sub = QFont("Segoe UI")
        self.f_sub.setPixelSize(11)
        self.f_chip = QFont("Segoe UI")
        self.f_chip.setPixelSize(10)
        self.f_chip.setWeight(QFont.DemiBold)

    def paintEvent(self, event):
        dark = bool(self.window().dark)
        th = glass.CATALOG_THEMES[dark]
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        if self.selected:
            c = QColor(skins.ACCENT)
            c.setAlpha(70 if dark else 55)
            p.setPen(Qt.NoPen)
            p.setBrush(c)
            p.drawRoundedRect(r, 14, 14)
        elif self.underMouse():
            p.setPen(Qt.NoPen)
            p.setBrush(css_color(th["card"]))
            p.drawRoundedRect(r, 14, 14)
        p.drawPixmap(QRectF(10, 12, 28, 28), self.icon_pix, QRectF(self.icon_pix.rect()))
        acc = QColor(skins.ACCENT).lighter(135) if dark else QColor(skins.ACCENT).darker(110)
        chip_w = 0
        if self.on:  # на рабочем столе — плашка цвета акцента
            text = tr("на столе")
            chip_w = QFontMetricsF(self.f_chip).horizontalAdvance(text) + 14
            box = QRectF(self.width() - chip_w - 10, 9, chip_w, 16)
            bg = QColor(skins.ACCENT)
            bg.setAlpha(55 if dark else 40)
            p.setPen(Qt.NoPen)
            p.setBrush(bg)
            p.drawRoundedRect(box, 8, 8)
            p.setFont(self.f_chip)
            p.setPen(acc)
            p.drawText(box, Qt.AlignCenter, text)
            chip_w += 14
        x = 48
        p.setFont(self.f_title)
        p.setPen(QColor(th["fg"]))
        w = self.width() - x - 10 - chip_w
        p.drawText(QRectF(x, 7, w, 20), Qt.AlignLeft | Qt.AlignVCenter,
                   QFontMetricsF(self.f_title).elidedText(self.cls.title, Qt.ElideRight, w))
        p.setFont(self.f_sub)
        p.setPen(QColor(th["dim"]))
        w = self.width() - x - 12
        p.drawText(QRectF(x, 27, w, 18), Qt.AlignLeft | Qt.AlignVCenter,
                   QFontMetricsF(self.f_sub).elidedText(self.cls.description, Qt.ElideRight, w))
        p.end()


class GroupHead(QWidget):
    """Подпись группы в списке: название и справа счётчик «на столе / всего» плашкой."""

    def __init__(self, name):
        super().__init__()
        self.name, self.on, self.total = name, 0, 0
        self.setFixedHeight(34)

    def set_counts(self, on, total):
        if (on, total) != (self.on, self.total):
            self.on, self.total = on, total
            self.update()

    def text(self):
        return self.name

    def paintEvent(self, event):
        dark = bool(self.window().dark)
        th = glass.CATALOG_THEMES[dark]
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        f = QFont("Segoe UI")
        f.setPixelSize(12)
        f.setWeight(QFont.DemiBold)
        p.setFont(f)
        p.setPen(QColor(th["dim"]))
        p.drawText(QRectF(12, 10, self.width() - 80, 22), Qt.AlignLeft | Qt.AlignVCenter, self.name.upper())
        line = css_color(th["cardline"])
        text = f"{self.on} / {self.total}"
        fc = QFont("Segoe UI")
        fc.setPixelSize(10)
        fc.setWeight(QFont.DemiBold)
        cw = QFontMetricsF(fc).horizontalAdvance(text) + 14
        box = QRectF(self.width() - cw - 10, 13, cw, 16)
        p.setPen(QPen(line, 1))
        p.setBrush(css_color(th["card"]))
        p.drawRoundedRect(box, 8, 8)
        p.setFont(fc)
        p.setPen(QColor(th["fg"]) if self.on else QColor(th["dim"]))
        p.drawText(box, Qt.AlignCenter, text)
        p.end()


class StagePreview(Preview):
    """Большое превью выбранного виджета на сцене. Снимки — свои (stage_…), с маленькими не путаются."""

    W, H = 600, 320
    CAP = 1.0

    # Фон сцены и виджет — разные слои: фон (пятна в цветах темы) рисуется сам и стоит на месте, в снимке —
    # только виджет на прозрачном. Так при смене виджета пружинит сама карточка, а не вся картинка с фоном
    # («надо именно виджет менять, а не всю картинку», 08.12.2026). Узор фона не зависит от масштаба
    # виджета (пятна — в долях кадра), поэтому стекло виджета, посчитанное по своей копии фона, с ним сходится.
    PREFIX = "stage2_"  # снимки «только виджет»; старые stage_ (с фоном) не подходят

    def shot_name(self, dark):
        return self.PREFIX + super().shot_name(dark)  # тема — уже в имени: сменили тему — новый снимок

    def compose(self):
        """Снимок — только виджет на прозрачном, на своём месте в кадре сцены."""
        if self.pix is None or getattr(self, "dst", None) is None:
            self.final = None
            return
        dpr = self.devicePixelRatioF()
        pix = QPixmap(int(self.W * dpr), int(self.H * dpr))
        pix.setDevicePixelRatio(dpr)
        pix.fill(Qt.transparent)
        p = QPainter(pix)
        p.setRenderHints(QPainter.Antialiasing | QPainter.SmoothPixmapTransform)
        p.drawPixmap(self.dst, self.pix, QRectF(self.pix.rect()))
        p.end()
        self.final = pix

    def backdrop(self, dark):
        """Фон сцены — скруглённые «обои» в цветах темы; один на тему, для всех виджетов."""
        dpr = self.devicePixelRatioF()
        key = (dark, skins.version, dpr)
        if getattr(self, "_bd_key", None) != key:
            self._bd_key = key
            scene = _scene(self.W, self.H, dark, self.scene_colors())
            img = glass.to_image(np.dstack([scene, np.full(scene.shape[:2], 255, np.uint8)]))
            pix = QPixmap(int(self.W * dpr), int(self.H * dpr))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            p = QPainter(pix)
            p.setRenderHints(QPainter.Antialiasing | QPainter.SmoothPixmapTransform)
            path = QPainterPath()
            path.addRoundedRect(QRectF(0, 0, self.W, self.H), 14, 14)
            p.setClipPath(path)
            p.drawImage(QRectF(0, 0, self.W, self.H), img)
            p.end()
            self._bd_pix = pix
        return self._bd_pix

    def scene_colors(self):
        """Фон сцены — в цветах темы оформления: акцент, второй акцент и оттенок стекла темы
        (пользователь: «чтобы при любой теме менялась», 08.12.2026)."""
        s = skins.current()
        tint = s.get("tint")
        third = QColor(tint[0]) if isinstance(tint, tuple) and isinstance(tint[0], str) and tint[0].startswith("#")             else QColor(skins.ACCENT).darker(140)
        if third.lightness() > 200 or third.lightness() < 30:  # белый «Иней» / почти чёрная «Ночь» — пятно акцента
            third = QColor(skins.ACCENT2).lighter(115)
        # кортеж, не список: _scene кэшируется (lru_cache) — список «unhashable» ронял превью (08.12.2026)
        return tuple((c.redF(), c.greenF(), c.blueF()) for c in (QColor(skins.ACCENT), QColor(skins.ACCENT2), third))

    def save_shot(self, name):
        try:
            os.makedirs(SHOTS, exist_ok=True)
            prefix = name[:len(self.PREFIX) + len(self.cls.key) + 3]  # stage2_<ключ>_<d|l>_
            for old in os.listdir(SHOTS):
                if old.startswith(prefix) and old != name:
                    try:
                        os.remove(os.path.join(SHOTS, old))
                    except OSError:
                        pass
            self.final.save(os.path.join(SHOTS, name), "PNG")
        except OSError as err:
            applog.line(f"превью: снимок сцены {self.cls.key} не сохранён ({err})")
        self.shown = name
        self.release()

    def set_cls(self, cls):
        old = getattr(self, "final", None)
        self.release()
        self.cls = cls
        self.shown = self.final = self.pix = self.bg = self.dst = None
        self.key = None
        self.spring(old)

    # «Пружина» при смене виджета (08.12.2026, вариант 3 из предложенных): прошлый виджет чуть сжимается
    # и гаснет, новый вырастает из центра с перелётом, как капля в переключателях. Анимируются готовые
    # картинки (прошлый снимок и новый final) — кадр дешёвый, идёт по частоте монитора (Tween).
    SPRING_MS = 560

    def spring(self, old):
        self.old_final = old
        self.k = 0.0
        if getattr(self, "_tw", None) is None:
            self._tw = Tween(self, duration=self.SPRING_MS)
            self._tw.valueChanged.connect(self._spring_step)
            self._tw.finished.connect(self._spring_done)
            self._grow = QEasingCurve(QEasingCurve.OutBack)
            self._grow.setOvershoot(1.9)
        self._tw.stop()
        self._tw.start()

    def _spring_step(self, v):
        self.k = v
        self.update()

    def _spring_done(self):
        self.k = None
        self.old_final = None
        self.update()

    def paintEvent(self, event):
        k = getattr(self, "k", None)
        if getattr(self, "final", None) is None:
            self.compose()
        p = QPainter(self)
        p.setRenderHints(QPainter.SmoothPixmapTransform | QPainter.Antialiasing)
        p.drawPixmap(0, 0, self.backdrop(bool(self.window().dark)))  # фон стоит на месте
        if k is None:
            if self.final is not None:
                p.drawPixmap(0, 0, self.final)
            p.end()
            return
        c = QPointF(self.width() / 2, self.height() / 2)

        def draw(pix, scale, opacity):
            if pix is None or opacity <= 0.01:
                return
            p.save()
            p.setOpacity(opacity)
            p.translate(c)
            p.scale(scale, scale)
            p.translate(-c)
            p.drawPixmap(0, 0, pix)
            p.restore()
        out = min(1.0, k / 0.32)  # прошлый: первая треть — сжаться на 8% и погаснуть
        draw(self.old_final, 1 - 0.08 * out, 1 - out)
        t = max(0.0, (k - 0.14) / 0.86)  # новый: чуть позже — вырасти с 86% с перелётом
        draw(self.final, 0.86 + 0.14 * self._grow.valueForProgress(t), min(1.0, t * 2.6))
        p.end()


class StageBox(QWidget):
    """Сцена: большое превью по центру. preview — как у карточки (её берёт очередь превью каталога)."""

    def __init__(self, cls):
        super().__init__()
        self.preview = StagePreview(cls)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addStretch()
        lay.addWidget(self.preview, alignment=Qt.AlignHCenter)
        lay.addStretch()
        self.setMinimumHeight(StagePreview.H + 20)


class IconChip(QAbstractButton):
    """Кнопка в полосе «Сейчас на рабочем столе»: значок виджета и название в стеклянной капсуле."""

    def __init__(self, key, text):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.setText(text)
        self.icon_pix = icons.app_icon(key, 18)
        self.setAttribute(Qt.WA_Hover)
        f = QFont("Segoe UI")
        f.setPixelSize(13)
        self.setFont(f)
        self.setFixedHeight(34)
        self.setMinimumWidth(int(QFontMetricsF(f).horizontalAdvance(text)) + 52)

    def paintEvent(self, event):
        dark = bool(self.window().dark)
        th = glass.CATALOG_THEMES[dark]
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.setPen(QPen(css_color(th["cardline"]), 1))
        p.setBrush(css_color(th["cardhover" if self.underMouse() else "card"]))
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        path = QPainterPath()
        path.addRoundedRect(r, r.height() / 2, r.height() / 2)
        skins.bevel(p, path, r, dark, 0.45)
        p.drawPixmap(QRectF(10, 8, 18, 18), self.icon_pix, QRectF(self.icon_pix.rect()))
        p.setPen(QColor(th["fg"]))
        p.drawText(QRectF(34, 0, self.width() - 44, self.height()), Qt.AlignLeft | Qt.AlignVCenter,
                   QFontMetricsF(self.font()).elidedText(self.text(), Qt.ElideRight, self.width() - 44))
        p.end()


class FactTile(core.GlassFrame):
    """Плитка-факт под сценой: крупное значение и подпись (как счётчики на виджетах)."""

    def __init__(self):
        super().__init__(objectName="tile")  # плитка внутри панели (стиль QFrame#tile)
        v = QVBoxLayout(self)
        v.setContentsMargins(14, 8, 14, 9)
        v.setSpacing(0)
        self.value = QLabel()
        self.value.setStyleSheet("font-family: 'Bahnschrift SemiBold'; font-size: 18px;")
        self.label = QLabel(objectName="dim")
        self.label.setStyleSheet("font-size: 11px;")
        v.addWidget(self.value)
        v.addWidget(self.label)

    def set(self, value, label):
        self.value.setText(value)
        self.label.setText(label)


class HScroll(QScrollArea):
    """Прокрутка вбок без полосы: колёсико мыши листает влево-вправо. По краям, где есть что листать,
    содержимое мягко растворяется в фоне окна (поверх — полупрозрачный градиент цвета фона).
    Маска прозрачности (QGraphicsOpacityEffect) на прокрутке роняла программу (08.12.2026) — только рисование."""

    FADE = 40  # ширина растворения, px

    def __init__(self, **kw):
        super().__init__(**kw)
        self.edges = EdgeFade(self)
        self.horizontalScrollBar().valueChanged.connect(lambda _: self.edges.update())
        self.horizontalScrollBar().rangeChanged.connect(lambda *_: self.edges.update())

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self.edges.setGeometry(self.rect())
        self.edges.raise_()

    def wheelEvent(self, event):
        bar = self.horizontalScrollBar()
        bar.setValue(bar.value() - event.angleDelta().y() - event.angleDelta().x())
        event.accept()


class EdgeFade(QWidget):
    """Градиенты цвета фона окна по краям прокрутки (там, где за краем ещё есть содержимое)."""

    def __init__(self, area):
        super().__init__(area)
        self.area = area
        self.setAttribute(Qt.WA_TransparentForMouseEvents)

    def paintEvent(self, event):
        win = self.window()
        img = getattr(win, "bg_img", None)
        if img is None:
            return
        base = img.pixelColor(img.width() // 2, img.height() // 2)
        bar = self.area.horizontalScrollBar()
        p = QPainter(self)
        w = min(self.area.FADE, self.width() // 3)
        for show, x0, x1 in ((bar.value() > 0, 0, w), (bar.value() < bar.maximum(), self.width(), self.width() - w)):
            if not show:
                continue
            g = QLinearGradient(x0, 0, x1, 0)
            solid = QColor(base)
            clear = QColor(base)
            clear.setAlpha(0)
            g.setColorAt(0, solid)
            g.setColorAt(1, clear)
            p.fillRect(QRectF(min(x0, x1), 0, w, self.height()), QBrush(g))
        p.end()


def section_card(title):
    """Карточка группы настроек справа: заголовок и место под содержимое. -> (карточка, раскладка)."""
    card = core.GlassFrame(objectName="card")
    lay = QVBoxLayout(card)
    lay.setContentsMargins(16, 12, 16, 14)
    lay.setSpacing(10)
    head = QLabel(title)
    head.setStyleSheet("font-size: 14px; font-weight: 600;")
    lay.addWidget(head)
    return card, lay


class Catalog(DesktopWidget):
    key = "catalog"
    title = tr("Каталог")
    keep_bottom = False  # окно программы — обычное, его можно поднимать

    def jelly_ok(self):
        """Окно настроек «Желе» не гнёт: в нём кнопки и ползунки, а желе рисует окно картинкой со сдвигом —
        клик попадал бы не туда, куда нарисовано (так и было: вкладка «Темы» сжималась, ползунок не ловился)."""
        return False

    def __init__(self):
        super().__init__()
        # своя тема у каталога не задана — та же, что выбрана для всех виджетов («Тема» внизу каталога)
        self.cfg.setdefault("theme", config.section("app").get("theme", "auto"))
        self.setWindowTitle(tr("Виджеты"))
        self.setWindowIcon(make_icon())
        self.instances = {}
        self.cards = {}
        self.sets = {}  # окна наборов «Фото» и «Гифки» (создаются при первом открытии)
        self.quitting = False

        # окно как у обычных программ: тень и скругление рисует Windows, поля под свою тень не нужны
        self.setContentsMargins(0, 0, 0, 0)
        # и не прозрачное: прозрачное (слоёное) окно Windows при развороте показывало в прежнем размере
        self.setAttribute(Qt.WA_TranslucentBackground, False)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(24, 18, 20, 22)
        lay.setSpacing(14)
        head = QHBoxLayout()
        titles = QVBoxLayout()
        titles.setSpacing(0)
        title = QLabel(tr("Виджеты"))
        title.setStyleSheet("font-size: 26px; font-weight: 600;")
        sub = QLabel(tr("Liquid Acrylic · виджет таскается мышью, правый клик по нему — меню"), objectName="dim")
        sub.setStyleSheet("font-size: 12px;")
        titles.addWidget(title)
        titles.addWidget(sub)
        # заголовок и подпись у разделов разной длины — место под них постоянное, по самому длинному:
        # иначе при переключении разделов вкладки справа от заголовка «убегают»
        big, small = QFont("Segoe UI Semibold"), QFont("Segoe UI")
        big.setPixelSize(26)
        small.setPixelSize(12)
        names = (tr("Виджеты"), tr("Остров"), tr("Погода"), tr("Темы"), tr("Моды"), tr("Настройки"))
        width = max([QFontMetricsF(big).horizontalAdvance(t) for t in names] +
                    [QFontMetricsF(small).horizontalAdvance(tr(t)) for t in self.SECTION_SUBS.values()])
        for w in (title, sub):
            w.setFixedWidth(int(width) + 12)
        head.addLayout(titles)
        head.addStretch()  # капсула разделов — по центру шапки
        # одно приложение — три раздела: виджеты, остров, погода (место — общее для виджетов и острова)
        self.section_bar = Segmented([("widgets", tr("Виджеты")), ("island", tr("Остров")), ("weather", tr("Погода")),
                                      ("themes", tr("Темы")), ("mods", tr("Моды"))],
                                     "widgets")
        self.section_bar.setToolTip(tr("Разделы настроек: виджеты, динамический остров, погода и место, темы, моды"))
        self.section_bar.changed.connect(self.show_section)
        head.addWidget(self.section_bar, alignment=Qt.AlignTop)
        head.addStretch()
        # появляется в шапке, когда на GitHub вышла новая версия (её находит updater раз в 6 часов)
        self.update_btn = PillButton(tr("Установить обновление"), accent=True)
        self.update_btn.setToolTip(tr("Вышла новая версия. Скачается и встанет поверх — виджеты и настройки останутся."))
        self.update_btn.hide()
        head.addWidget(self.update_btn, alignment=Qt.AlignTop)
        head.addSpacing(8)
        self.title_label, self.sub_label = title, sub
        self.gear_btn = TitleButton("gear")
        self.gear_btn.setToolTip(tr("Настройки") + "\n" + tr("Запуск с Windows, игровой режим, магнит, стекло всех виджетов"))
        self.gear_btn.clicked.connect(lambda: self.show_section("settings"))
        head.addWidget(self.gear_btn, alignment=Qt.AlignTop)
        head.addSpacing(6)
        support_btn = TitleButton("heart", tr("Поддержать автора"))
        support_btn.setToolTip(tr("Поддержать автора") + "\n"
                               + tr("Откроет страницу проекта на Boosty. Программа бесплатная — это по желанию."))
        support_btn.clicked.connect(bugreport.support)
        head.addWidget(support_btn, alignment=Qt.AlignTop)
        head.addSpacing(6)
        bug_btn = TitleButton("bug", tr("Сообщить о баге"))
        bug_btn.setToolTip(tr("Сообщить о баге") + "\n" + tr("Откроет наш Telegram-канал — напиши в комментариях, что случилось."))
        bug_btn.clicked.connect(lambda: self.report_bug(bug_btn))
        head.addWidget(bug_btn, alignment=Qt.AlignTop)
        head.addSpacing(6)
        minimize = TitleButton("min")
        minimize.setToolTip(tr("Свернуть"))
        minimize.clicked.connect(self.showMinimized)
        head.addWidget(minimize, alignment=Qt.AlignTop)
        self.max_btn = TitleButton("max")
        self.max_btn.setToolTip(tr("Развернуть"))
        self.max_btn.clicked.connect(lambda: self.showNormal() if self.isMaximized() else self.showMaximized())
        head.addWidget(self.max_btn, alignment=Qt.AlignTop)
        close = TitleButton("close")
        close.setToolTip(tr("Закрыть (виджеты продолжат работать, значок — в трее)"))
        close.clicked.connect(self.close)
        head.addWidget(close, alignment=Qt.AlignTop)
        lay.addLayout(head)

        # карточки — в прокрутке: виджетов много, окно не должно вылезать за экран
        content = self.grid = FlowGrid(244, 196, 12, right=6)
        content.setAttribute(Qt.WA_TranslucentBackground)
        for cls in widgets.ALL:
            card = Card(cls, lambda c=cls: self.toggle(c),
                        (lambda c=cls: self.open_set(c.key)) if cls.key in widgets.COPYABLE else None)
            card.setFixedSize(244, 196)
            content.add(card)
            self.cards[cls.key] = card
        self.scroll = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
        self.scroll.setWidget(content)
        self.scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.scroll.setStyleSheet(SCROLL_STYLE)
        self.scroll.viewport().setAutoFillBackground(False)
        self.fit_scroll()
        # ширина — по окну (её задаёт нижняя панель настроек): карточки раскладываются на всю ширину, см. FlowGrid
        self.scroll.setMinimumWidth(COLUMNS * 256 - 12 + 6 + 10)
        # крутят колёсико — превью не трогаем; догоняют, когда прокрутка остановилась
        self.scroll_rest = QTimer(self, singleShot=True, interval=150, timeout=self.refresh_previews)
        self.scroll.verticalScrollBar().valueChanged.connect(lambda _: self.scroll_rest.start())
        page = QWidget()
        page.setAttribute(Qt.WA_TranslucentBackground)
        page_lay = QVBoxLayout(page)
        page_lay.setContentsMargins(0, 0, 0, 0)
        page_lay.setSpacing(14)
        sort_row = QHBoxLayout()
        sort_row.setContentsMargins(4, 0, 0, 0)
        sort_row.setSpacing(10)
        sort_label = QLabel(tr("Порядок"), objectName="dim")
        sort_row.addWidget(sort_label)
        mode = config.section("app").get("catalog_sort", "default")
        self.sort_bar = Segmented([("default", tr("Обычный")), ("az", tr("А–Я")), ("on", tr("Включённые"))],
                                  mode if mode in ("default", "az", "on") else "default")
        self.sort_bar.setToolTip(tr("Порядок карточек: как задумано, по алфавиту или сначала те, что на рабочем столе"))
        self.sort_bar.changed.connect(self.set_sort)
        sort_row.addWidget(self.sort_bar)
        sort_row.addStretch()
        refresh_top = PillButton(tr("Обновить виджеты"))
        refresh_top.setToolTip(tr("Виджеты съехали, пропали или зависли (например, после игры) — вернуть их\n"
                                  "на свои места, показать и перерисовать стекло. Ничего не сбрасывается."))
        refresh_top.clicked.connect(self.refresh_widgets)
        sort_row.addWidget(refresh_top)
        # прежняя сетка карточек и порядок — скрыты (на них держатся переключатели, счётчики и моды),
        # на виду — галерея (build_gallery)
        self.old_holder = QWidget(page)
        old_lay = QVBoxLayout(self.old_holder)
        old_lay.addLayout(sort_row)
        old_lay.addWidget(self.scroll)
        self.old_holder.hide()
        self.build_gallery(page_lay)

        # настройки приложения — своя страница «Настройки» (шестерёнка в шапке), карточками, как в настройках
        # телефона: раньше это была панель из двух плотных строк под каталогом — тесно и непонятно
        # карточки собираются как раньше (в две колонки), потом раскладываются по разделу-галерее
        # (build_settings_pane): группы слева, карточка выбранной группы справа, превью стекла по центру
        settings = QWidget()
        settings.setAttribute(Qt.WA_TranslucentBackground)
        cols = QHBoxLayout(settings)
        cols.setContentsMargins(0, 0, 6, 0)
        cols.setSpacing(12)
        left, right = QVBoxLayout(), QVBoxLayout()
        left.setSpacing(12)
        right.setSpacing(12)
        cols.addLayout(left, 1)
        cols.addLayout(right, 1)

        def add(grid, r, text, control, tip, note, extra=None):
            """Строка настройки: слева название и мелко короткое пояснение, справа переключатель;
            полное пояснение — в подсказке при наведении."""
            box = QVBoxLayout()
            box.setSpacing(1)
            label = QLabel(text)
            label.setToolTip(tip)
            box.addWidget(label)
            note = QLabel(note, objectName="dim", wordWrap=True)
            note.setStyleSheet("font-size: 11px;")
            note.setToolTip(tip)
            box.addWidget(note)
            control.setToolTip(tip)
            grid.addLayout(box, r, 0)
            grid.addWidget(control, r, 1, Qt.AlignRight | Qt.AlignVCenter)
            if extra is not None:
                grid.addWidget(extra, r, 2, Qt.AlignRight | Qt.AlignVCenter)
            return r + 1

        def card(title, sub=None):
            c, g = sections.section_card(title, sub)
            g.setColumnStretch(0, 1)
            g.setColumnStretch(3, 0)
            return c, g

        app = config.section("app")
        # ---- запуск и работа
        box, grid = card(tr("Запуск и работа"))
        r = 0
        self.autostart = Switch()
        self.autostart.set_quiet(autostart_enabled())
        self.autostart.toggled.connect(set_autostart)
        r = add(grid, r, tr("Запускать с Windows"), self.autostart,
                tr("Виджеты сами запускаются при входе в Windows — тихо, значком в трее."),
                tr("Тихо, значком в трее"))
        game_tip = tr("Пока открыта игра или видео на весь экран, виджеты замирают на всех мониторах:\n"
                      "не рисуют, не снимают стекло и не опрашивают датчики, пинг и плеер.\n"
                      "Закрыл или свернул игру — сразу оживают со свежими данными.\n"
                      "Выкл — замирают только виджеты на мониторе с игрой, на втором видны пинг и температура.")
        self.game_pause = Switch()
        self.game_pause.set_quiet(app.get("game_pause", True))
        self.game_pause.toggled.connect(self.set_game_pause)
        r = add(grid, r, tr("Игровой режим"), self.game_pause, game_tip,
                tr("В игре и видео на весь экран виджеты замирают"))
        self.on_shots = Switch()
        self.on_shots.set_quiet(bool(app.get("on_screenshots")))
        self.on_shots.toggled.connect(self.set_on_screenshots)
        r = add(grid, r, tr("Видно в стримах и на скриншотах"), self.on_shots,
                tr("Обычно виджеты прячутся от снимков экрана — так живое стекло видит, что под ним;\n"
                   "при PrtSc и Win+Shift+S они показываются сами.\n"
                   "Включи, чтобы их было видно в демонстрации экрана Discord, OBS, «Ножницах» и записи экрана.\n"
                   "Тогда стекло берётся из обоев или кадра Wallpaper Engine (окна под виджетом не просвечивают).\n"
                   "У острова — свой такой тумблер: «Остров» → «Вид»."),
                tr("Демонстрация в Discord, OBS, «Ножницы»"))
        self.streams_auto = Switch()
        self.streams_auto.set_quiet(bool(app.get("streams_auto", False)))
        self.streams_auto.toggled.connect(self.set_streams_auto)
        r = add(grid, r, tr("Только пока открыт OBS"), self.streams_auto,
                tr("«Видно в стримах» включается само, пока запущен OBS, Streamlabs, XSplit, Twitch Studio или vMix.\n"
                   "Без них — обычный живой акрил: быстрее и легче для процессора,\n"
                   "с «Повышенным обновлением» — до 60 кадров. Действует и на остров."),
                tr("Стримы — только когда открыт OBS"))
        left.addWidget(box)

        # ---- рабочий стол
        box, grid = card(tr("Рабочий стол"))
        r = 0
        # закрепить места и магнит — раз виджеты таскаются всегда, случайно сдвинуть их легко
        for key, text, default, tip, note in (
                ("locked", tr("Закрепить"), False,
                 tr("Виджеты не сдвинуть мышью — случайно не уедут.\n"
                    "Клики, меню, свайп у фото и прокрутка работают как обычно."),
                 tr("Виджеты не сдвинуть мышью")),
                ("snap", tr("Магнит"), True,
                 tr("Виджет липнет к краям экрана и к соседним виджетам — ровными рядами.\n"
                    "Выкл — ставится точно куда отпустил. Разово без магнита — тащить с Alt."),
                 tr("Липнут к краям экрана и друг к другу"))):
            sw = Switch()
            sw.set_quiet(bool(app.get(key, default)))
            sw.toggled.connect(lambda on, k=key: self.set_app_flag(k, on))
            r = add(grid, r, text, sw, tip, note)
        refresh_btn = PillButton(tr("Обновить виджеты"))
        refresh_btn.clicked.connect(self.refresh_widgets)
        r = add(grid, r, tr("Съехали или зависли"), refresh_btn,
                tr("Виджеты съехали, пропали или зависли (например, после игры) — вернуть их\n"
                   "на свои места, показать и перерисовать стекло. Ничего не сбрасывается."),
                tr("Вернуть по местам — ничего не сбросится"))
        left.addWidget(box)

        # ---- программа
        box, grid = card(tr("Программа"))
        r = 0
        self.lang = Segmented(list(LANGS), LANG)
        self.lang.changed.connect(self.set_lang)
        r = add(grid, r, tr("Язык"), self.lang, tr("Язык меняется перезапуском программы (пара секунд)."),
                tr("Перезапуск — пара секунд"))
        quit_btn = PillButton(tr("Выйти из программы"))
        quit_btn.clicked.connect(self.quit)
        r = add(grid, r, tr("Закрыть совсем"), quit_btn,
                tr("Закрыть программу совсем: виджеты уберутся с рабочего стола, значок в трее пропадёт."),
                tr("Виджеты уберутся со стола, значок из трея пропадёт"))
        left.addWidget(box)
        left.addStretch()

        # ---- стекло
        box, grid = card(tr("Стекло виджетов"),
                         tr("Для всех виджетов разом. Одному виджету — правый клик по нему → «Стекло»."))
        r = 0
        theme_tip = (tr("Тема всех виджетов разом.\n"
                     "Авто — каждый виджет сам по цвету обоев под ним: над светлым — светлое стекло и тёмный текст,\n"
                     "над тёмным — тёмное стекло и белый текст.\n"
                     "Тёмная / Светлая — у всех одинаково. Одному виджету — в его меню (правый клик → Стекло)."))
        self.theme_all = Segmented([("auto", tr("Авто")), ("dark", tr("Тёмная")), ("light", tr("Светлая"))],
                                   app.get("theme", "auto"))
        self.theme_all.changed.connect(self.set_theme_all)
        r = add(grid, r, tr("Тема"), self.theme_all, theme_tip, tr("Авто — по обоям под каждым виджетом"))
        self.acrylic = Switch()
        self.acrylic.set_quiet(app.get("acrylic", True))
        self.acrylic.toggled.connect(self.set_acrylic)
        r = add(grid, r, tr("Акрил"), self.acrylic,
                tr("Вкл — настоящий акрил: под виджетом размыто то, что за ним (и живые обои),\n"
                   "«Размытие» и «Замутнение» его настраивают; «Заливка» не нужна — стекло сплошное.\n"
                   "Выкл — простая полупрозрачная изморозь, её плотность — «Заливка»."),
                tr("Под виджетом размыто то, что за ним"))
        self.boost = Switch()
        self.boost.set_quiet(bool(app.get("boost_refresh", False)))
        self.boost.toggled.connect(self.set_boost)
        # плашка под переключателем (видна, пока он включён): свой цвет — тема её не перекрашивает
        self.boost_warn = WarnChip(tr("Высокая нагрузка: заметно больше процессора и ОЗУ"))
        self.boost_warn.set_text(self.boost_warn.text, strong=True)
        self.boost_warn.setVisible(bool(app.get("boost_refresh", False)))
        grid.addWidget(self.boost_warn, r + 1, 0, 1, 3, Qt.AlignLeft)
        r = add(grid, r, tr("Повышенное обновление"), self.boost,
                tr("Вкл — стекло виджетов обновляется вчетверо чаще (120 раз в секунду вместо 30),\n"
                   "пока двигаешь мышь, окна или идут живые обои: плавнее, но больше нагрузки на процессор.\n"
                   "В покое стекло обновляется редко в любом случае."),
                tr("Вчетверо чаще: плавнее, но больше нагрузки"))
        r += 1  # строка плашки
        self.glass_labels = {}
        for key, text, lo, hi, default, unit, tip, note in (
                ("blur", tr("Размытие"), 0, 10, glass.BLUR, "",
                 tr("Насколько размыто то, что под стеклом.\n"
                 "С акрилом Windows: 0 — без размытия, 1–4 — лёгкое размытие, 5–10 — полный акрил.\n"
                 "Без него: 0 — видно чётко, 10 — сплошные мягкие пятна."),
                 tr("0 — чётко, 10 — мягкие пятна")),
                ("haze", tr("Замутнение"), glass.HAZE_MIN, 100, 50, "%",
                 tr("Сколько серой (тёмное стекло) или молочной (светлое) дымки поверх размытого.\n"
                 "0 — чистые цвета, 100 — почти сплошная дымка.\n"
                 "В минусе — ещё и без приглушения: под стеклом сочные, яркие цвета."),
                 tr("Дымка поверх цвета; в минусе — сочнее")),
                ("fill", tr("Заливка"), 20, 100, 62, "%",
                 tr("Насколько плотное стекло у всех виджетов (и живое, и изморозь).\n"
                 "100% — сплошная плитка, ничего не просвечивает; 20% — почти прозрачное."),
                 tr("Плотность стекла без акрила"))):
            value = app.get(key, default)
            slider = QSlider(Qt.Horizontal, minimum=lo, maximum=hi, value=value)
            slider.setFixedWidth(170)
            slider.valueChanged.connect(lambda v, k=key: self.set_glass(k, v))
            label = QLabel(f"{value}{unit}", objectName="dim")
            label.setFixedWidth(42)
            label.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
            r = add(grid, r, text, slider, tip, note, label)
            self.glass_labels[key] = (label, "", unit)
        right.addWidget(box)
        right.addStretch()
        groups = [lay_.itemAt(i).widget() for lay_ in (left, right) for i in range(lay_.count())
                  if lay_.itemAt(i).widget() is not None]
        self.settings_page = self.build_settings_pane(groups)
        self.stack = QStackedWidget()
        self.stack.setAttribute(Qt.WA_TranslucentBackground)
        self.stack.addWidget(page)
        self.pages = {"widgets": page}
        # разделы в виде галереи (08.12.2026): логика — прежние классы из sections.py, раскладка — page_*.py
        for name, sec in (("island", page_island.IslandPane(Switch, Segmented)),
                          ("weather", page_weather.WeatherPane(Switch, Segmented, PillButton)),
                          ("themes", page_themes.ThemesPane(Segmented, PillButton, Switch)),
                          ("mods", self.make_mods_pane()),
                          ("settings", self.settings_page)):
            holder = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
            holder.setWidget(sec)
            holder.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
            holder.setStyleSheet(SCROLL_STYLE)
            holder.viewport().setAutoFillBackground(False)
            self.stack.addWidget(holder)
            self.pages[name] = holder
        lay.addWidget(self.stack)
        self.tray = None
        self.told_tray = False

        for cls in widgets.ALL:
            if config.section(cls.key).get("visible"):
                try:
                    self.toggle(cls)
                except Exception as _err:  # один сломанный виджет (испорченные настройки, нет нужной службы Windows)
                    applog.error("main.Catalog.__init__", _err)
                    self.instances.pop(cls.key, None)
                    self.cards[cls.key].switch.set_quiet(False)
            else:
                self.cards[cls.key].switch.set_quiet(False)
        activity.copies = self
        QTimer.singleShot(0, lambda: self.apply_sort(animate=False))
        for base, nums in self.copy_list().items():  # свои копии фото и гифок
            for n in nums:
                cls = widgets.copy_class(base, n)
                if config.section(cls.key).get("visible", True):
                    try:
                        self.toggle(cls)
                    except Exception as _err:
                        applog.error("main.Catalog.copies", _err)
                        self.instances.pop(cls.key, None)
        self.refresh_counts()

        # превью обновляются раз в секунду, только пока каталог открыт
        self.preview_timer = QTimer(self, interval=2000, timeout=self.refresh_previews)  # чаще — зря грузит процессор
        self.shadow_ready.connect(self.on_shadow)
        # тема задана — оформление на все сотни элементов окна (~240 мс) сейчас, пока окно скрыто,
        # а не рывком при первом открытии
        if self.cfg.get("theme") in ("dark", "light"):
            self.set_dark(self.cfg["theme"] == "dark")
        self.build_queue = []
        self.build_timer = QTimer(self, interval=16, timeout=self.build_next)

    shadow_ready = Signal(object, object)

    # ---------- окно как у обычных программ ----------
    # 07.12.2026 (пользователь: «каталог как обычное окно, а не как часть виджетов»): раньше это был большой
    # виджет — своя тень в прозрачном поле, тащится за любое место, края не тянутся, Win+стрелки не работают.
    # Теперь рамку Windows оставляем, но не рисуем (WM_NCCALCSIZE: всё окно — содержимое): тень, скругление,
    # прилипание к краям экрана, разворот, растягивание за край и анимации — системные. Шапка — наша, как была.

    WIN_RADIUS = 8  # скругление окна Windows 11: углы обрезает сама система, стекло — под них

    def card(self):
        return self.rect()  # без поля под свою тень

    def make_shadow(self, card, dark):
        self.shadow_img = None  # тень — от Windows

    def on_shadow(self, want, img):
        pass

    def _rim_draw(self, p, card):
        pass  # тонкую рамку окна рисует Windows 11

    def mousePressEvent(self, event):
        pass  # окно тащат за шапку (её отдаёт Windows, см. nativeEvent), а не за любое место, как виджет

    def mouseMoveEvent(self, event):
        pass

    def mouseReleaseEvent(self, event):
        pass

    def _frame(self):
        """Толщина рамки Windows (физ. пиксели): развёрнутое окно система выносит за край экрана на неё."""
        user32 = ctypes.windll.user32
        dpi = user32.GetDpiForWindow(int(self.winId())) or 96
        return user32.GetSystemMetricsForDpi(32, dpi) + user32.GetSystemMetricsForDpi(92, dpi)  # SIZEFRAME + PADDED

    def _caption(self, local):
        """Точка шапки, за которую окно тащат (не кнопка, не вкладки): пустое место и заголовок с подписью."""
        bottom = self.section_bar.mapTo(self, QPoint(0, self.section_bar.height())).y() + 8
        if local.y() > bottom:
            return False
        child = self.childAt(local)
        return child is None or child in (self.title_label, self.sub_label)

    def nativeEvent(self, event_type, message):
        msg = ctypes.wintypes.MSG.from_address(int(message))
        if msg.message == 0x0083 and msg.wParam:  # WM_NCCALCSIZE: рамку не рисуем — всё окно наше
            if ctypes.windll.user32.IsZoomed(msg.hWnd):
                r = ctypes.wintypes.RECT.from_address(msg.lParam)
                f = self._frame()
                r.left += f
                r.top += f
                r.right -= f
                r.bottom -= f
            return True, 0
        if msg.message == 0x0084:  # WM_NCHITTEST: края — растянуть, шапка — тащить, остальное — кнопки и карточки
            x = ctypes.c_short(msg.lParam & 0xFFFF).value
            y = ctypes.c_short((msg.lParam >> 16) & 0xFFFF).value
            r = ctypes.wintypes.RECT()
            ctypes.windll.user32.GetWindowRect(msg.hWnd, ctypes.byref(r))
            if not ctypes.windll.user32.IsZoomed(msg.hWnd):
                b = round(6 * self.devicePixelRatioF())
                left, right = x < r.left + b, x >= r.right - b
                top, bottom = y < r.top + b, y >= r.bottom - b
                code = {(True, False, True, False): 13, (False, True, True, False): 14,
                        (True, False, False, True): 16, (False, True, False, True): 17}.get((left, right, top, bottom))
                if code is None:
                    code = 10 if left else 11 if right else 12 if top else 15 if bottom else None
                if code is not None:
                    return True, code
            dpr = self.devicePixelRatioF()
            if self._caption(QPoint(round((x - r.left) / dpr), round((y - r.top) / dpr))):
                return True, 2  # HTCAPTION: тащить, двойной клик — развернуть, прилипание к краям
            return True, 1  # HTCLIENT
        if msg.message == 0x0232:  # WM_EXITSIZEMOVE: передвинули или растянули — запомнить
            if not self.isMaximized():
                self.cfg["x"], self.cfg["y"] = self.x(), self.y()
                self.cfg["w"], self.cfg["h"] = self.width(), self.height()
                config.save()
        return super().nativeEvent(event_type, message)

    def native_frame(self):
        """Стили и тень окна: рамка (её не видно, но с ней работают края, Win+стрелки и анимации), тень DWM
        и скругление Windows 11."""
        hwnd = int(self.winId())
        user32 = ctypes.windll.user32
        style = user32.GetWindowLongW(hwnd, GWL_STYLE)
        user32.SetWindowLongW(hwnd, GWL_STYLE, style | WS_MINIMIZEBOX | WS_SYSMENU | 0x00010000 | 0x00040000
                              | 0x00C00000)  # MAXIMIZEBOX, THICKFRAME, CAPTION
        try:
            dwm = ctypes.windll.dwmapi

            class MARGINS(ctypes.Structure):
                _fields_ = [("l", ctypes.c_int), ("r", ctypes.c_int), ("t", ctypes.c_int), ("b", ctypes.c_int)]
            dwm.DwmExtendFrameIntoClientArea(hwnd, ctypes.byref(MARGINS(1, 1, 1, 1)))  # с ним DWM рисует тень
            pref = ctypes.c_int(2)  # DWMWCP_ROUND
            dwm.DwmSetWindowAttribute(hwnd, 33, ctypes.byref(pref), 4)
        except Exception as err:  # Windows 10: скругления нет — окно просто с прямыми углами
            applog.error("main.Catalog.native_frame", err)
        user32.SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020)  # FRAMECHANGED

    def rebuild_now(self):
        """Каталог большой: стекло под ним — ~80 мс (у виджета ~12). Считать его на каждом движении мыши
        в главном потоке — окно едет рывками. Пока тащат — в фоне, заказы склеиваются; окно едет плавно."""
        self.rebuild()

    SECTION_SUBS = {
        "widgets": "Liquid Acrylic · виджет таскается мышью, правый клик по нему — меню",
        "island": "Динамический остров вверху экрана: вид, стекло и что на нём показывать",
        "weather": "Место и сайт погоды — для виджетов погоды и пилюли острова",
        "themes": "Цвет стекла и кнопок — у всех виджетов и острова сразу",
        "mods": "Дополнения от сообщества, проверенные автором Liquid Desktop",
        "settings": "Запуск, рабочий стол и стекло — для всех виджетов сразу",
    }

    def show_section(self, name):
        """Раздел окна: «Виджеты» (каталог), «Остров», «Погода»."""
        if name not in self.pages:
            return
        self.section_bar.set_quiet(name)  # «Настройки» — не вкладка: капля прячется, горит шестерёнка
        self.gear_btn.active = name == "settings"
        self.gear_btn.update()
        old, new = self.stack.currentWidget(), self.pages[name]
        self.title_label.setText({"widgets": tr("Виджеты"), "island": tr("Остров"), "weather": tr("Погода"),
                                  "themes": tr("Темы"), "mods": tr("Моды"), "settings": tr("Настройки")}[name])
        self.sub_label.setText(tr(self.SECTION_SUBS[name]))
        if new is not old:
            order = list(self.pages.values())
            self.stack.setCurrentWidget(new)
            if self.isVisible():
                self.slide_in(new, 1 if order.index(new) > order.index(old) else -1)
            for w in (self.title_label, self.sub_label):  # заголовок тоже приезжает вместе со страницей
                if self.isVisible():
                    self.slide_in(w, 1 if order.index(new) > order.index(old) else -1, 18, 260)
        if name == "widgets":
            self.refresh_previews()

    def slide_in(self, w, direction, shift=40, ms=340):
        """Страница въезжает со стороны выбранного раздела и проявляется — вслед за каплей переключателя."""
        stack = w.parentWidget()
        others = [stack.widget(i) for i in range(stack.count())] if isinstance(stack, QStackedWidget) else []
        for other in [w] + [o for o in others if o is not w]:  # и снимки соседних страниц — долой сразу
            prev = getattr(other, "_slide", None)
            if prev is not None:
                prev.stop()
                prev.finished.emit()
        # Едет не сама страница, а её снимок: прозрачность (QGraphicsOpacityEffect) над живой страницей
        # заставляла Qt каждый кадр рисовать её заново со всеми карточками — выходило ~30 кадров в секунду
        # вместо частоты монитора (08.12.2026). Снимок — один раз в начале, дальше кадр — одна картинка.
        ghost = SlideGhost(w)
        # спрятанный — место в раскладке держит: иначе заголовок раздела на время анимации «пропадал»
        # из шапки, она становилась ниже и страница подпрыгивала на него (08.12.2026)
        policy = w.sizePolicy()
        policy.setRetainSizeWhenHidden(True)
        w.setSizePolicy(policy)
        w.hide()
        anim = Tween(self, duration=ms, easingCurve=QEasingCurve(QEasingCurve.OutCubic))

        def frame(t):
            ghost.set(min(1.0, t * 1.4), round(shift * direction * (1 - t)))

        def done():
            w._slide = None
            ghost.deleteLater()
            # показать, только если страница всё ещё выбрана: при быстром переключении разделов прошлая
            # анимация завершается досрочно, и её страница всплывала поверх новой (08.12.2026)
            stack = w.parentWidget()
            if not isinstance(stack, QStackedWidget) or stack.currentWidget() is w:
                w.show()
        anim.valueChanged.connect(frame)
        anim.finished.connect(done)
        w._slide = anim
        frame(0.0)
        anim.start()

    def refresh_previews(self):
        if self._drag is not None:  # тащат окно — превью подождут, иначе секундные рывки
            return
        if self.scroll_rest.isActive():
            return
        # только карточки, которые сейчас видно в прокрутке — остальные не рисуем зря.
        # Готовые — обновить сразу (дёшево); новые — в очередь, по одной между кадрами (иначе зависание на секунды)
        self.build_queue = []
        self.refresh_counts()
        boxes = list(self.cards.values()) + [getattr(self, n) for n in ("stage", "settings_stage") if hasattr(self, n)]
        if getattr(getattr(self, "mods_pane", None), "live", None) is not None:
            boxes.append(self.mods_pane.live)
        for card in boxes:
            if card.visibleRegion().isEmpty():
                continue
            if card.preview.ready():
                card.preview.refresh(bool(self.dark))
            else:
                self.build_queue.append(card)
        if self.build_queue and not self.build_timer.isActive():
            self.build_timer.start()

    def build_next(self):
        """Одно новое превью за раз; окно между ними успевает отрисоваться и ответить мыши."""
        while self.build_queue:
            card = self.build_queue.pop(0)
            if self.isVisible() and not self.isMinimized() and self._drag is None                     and not card.visibleRegion().isEmpty() and not card.preview.ready():
                card.preview.refresh(bool(self.dark))
                break
        if not self.build_queue:
            self.build_timer.stop()

    def showEvent(self, event):
        super().showEvent(event)
        # окно без рамки, но сворачивается как обычное: кнопкой, кликом по значку на панели задач, Win+D
        self.native_frame()
        # превью — после плавного появления окна (260 мс): новое превью строится 20–350 мс и рвало анимацию;
        # пока — последние кадры превью, они сохраняются между открытиями
        QTimer.singleShot(350, self.refresh_previews)
        QTimer.singleShot(400, self.scroll_to_pick)
        self.preview_timer.start()

    def release(self):
        """Окно убрали с глаз: отпустить превью и своё стекло (окно большое — снимок под ним,
        стекло и картинка рамки вместе с чёткостью экрана — это десятки МБ). При показе всё соберётся заново."""
        self.preview_timer.stop()
        for card in self.cards.values():
            card.preview.release()
        for n in ("stage", "settings_stage"):
            if hasattr(self, n):
                getattr(self, n).preview.release()
        if getattr(getattr(self, "mods_pane", None), "live", None) is not None:
            self.mods_pane.live.preview.release()
        self.glass_img = self.last_src = self._chrome_pix = None
        self._chrome_key = None
        # стекло отпустили — значит и пометку «уже нарисовано» снять: иначе при следующем показе окно считало,
        # что матовое стекло на месте, не рисовало его заново и открывалось прозрачным (через раз)
        self.flat_key = None
        self.due, self.same = 0.0, 0  # покажут снова — стекло снять сразу

    def hideEvent(self, event):
        self.release()
        super().hideEvent(event)

    def changeEvent(self, event):
        # свёрнуто — превью не обновляем
        if event.type() == QEvent.WindowStateChange:
            if hasattr(self, "max_btn"):  # значок: развернуть / вернуть как было
                self.max_btn.update()
                self.max_btn.setToolTip(tr("Свернуть в окно") if self.isMaximized() else tr("Развернуть"))
            if self.isMinimized():
                self.release()
            elif self.isVisible():
                self.refresh_previews()
                self.preview_timer.start()
        super().changeEvent(event)

    # ---------- окно ----------

    def apply_flags(self):
        # главное окно приложения: есть на панели задач, сворачивается; рамку рисуем сами
        self.setWindowFlags(Qt.FramelessWindowHint | Qt.Window | Qt.WindowMinimizeButtonHint)

    # окно настроек — сплошное, без акрила (пользователь: «убери акрил в этих настройках»): не снимает экран,
    # не прячется от скриншотов и не зависит от того, что за ним (чёрные обои давали чёрное окно)
    def flat_mode(self):
        return True

    def update_flat(self):
        """Фон окна — от темы, не от размера: маленькая картинка, растянутая на всё окно (paintEvent). Раньше фон
        во весь размер считался на каждый шаг, пока окно тянут за край, — 0.37 с на шаг, окно «жёстко лагало»
        (07.12.2026). Середина картинки — без света у края (он бы растянулся в широкую полосу)."""
        theme = self.cfg.get("theme", "auto")
        dark = self.auto_dark() if theme == "auto" else theme == "dark"
        if self.flat_key != (dark, skins.version):
            self.flat_key = (dark, skins.version)
            if dark:
                self.bg_img = glass.render_flat(96, 96, 0, dark, 100).copy(24, 24, 48, 48)
            else:  # светлое: серый фон под белыми панелями (белое на белом сливалось)
                self.bg_img = QImage(48, 48, QImage.Format_ARGB32_Premultiplied)
                self.bg_img.fill(QColor(229, 231, 237))
            self.set_dark(dark)
            self.update()

    def paintEvent(self, event):
        """Фон — растянутая картинка, готовая под размер окна: растягивать на каждом кадре анимации
        (перелистывание, капля, тумблеры перерисовывают кусок окна) — лишние миллисекунды на кадр."""
        if getattr(self, "bg_img", None) is None:
            self.update_flat()
        dpr = self.devicePixelRatioF()
        key = (self.size().toTuple(), dpr, self.bg_img.cacheKey())
        if getattr(self, "_bg_key", None) != key:
            self._bg_key = key
            pix = QPixmap(max(1, round(self.width() * dpr)), max(1, round(self.height() * dpr)))
            pix.setDevicePixelRatio(dpr)
            q = QPainter(pix)
            q.setRenderHint(QPainter.SmoothPixmapTransform)
            q.drawImage(QRectF(self.rect()), self.bg_img)
            q.end()
            self._bg_pix = pix
        r = QRectF(event.rect())  # и цель, и источник — QRectF: с QRect + QRectF PySide не находит drawPixmap,
        p = QPainter(self)        # рисовальщик оставался открытым и программа падала (08.12.2026)
        p.drawPixmap(r, self._bg_pix, QRectF(r.topLeft() * dpr, r.size() * dpr))
        p.end()

    def moveEvent(self, event):
        QWidget.moveEvent(self, event)  # не виджет: ни стекла, ни желе, ни подложки — просто окно
        self._rect_cache = None

    def resizeEvent(self, event):
        QWidget.resizeEvent(self, event)
        self.update()

    @staticmethod
    def auto_dark():
        """Тема «Авто» у окна: как у Windows (тёмный режим приложений)."""
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as k:
                return not winreg.QueryValueEx(k, "AppsUseLightTheme")[0]
        except OSError:
            return True

    def open(self):
        if not getattr(self, "_sized", False):  # размер — как растянули в прошлый раз, впервые — по карточкам
            self._sized = True
            g = self.screen().availableGeometry()
            if "w" in self.cfg:
                self.resize(min(self.cfg["w"], g.width()), min(self.cfg["h"], g.height()))
            else:
                self.adjustSize()
                self.resize(self.width(), min(g.height() - 40, self.height() + self.scroll_want - self.scroll.height()))
        if "x" not in self.cfg:  # первый раз — по центру экрана
            self.move(self.screen().availableGeometry().center() - self.rect().center())
        if not self.isVisible():
            # прозрачным — ещё ДО показа: окно с прозрачностью Windows при повторном показе сперва выводит
            # последний кадр перед закрытием в полную яркость, а плавное появление (showEvent) ставит 0 уже
            # после — каталог мигал: открылся, пропал, снова открылся
            self.setWindowOpacity(0.0)
        if self.isMinimized():
            self.showNormal()
        self.show()
        self.raise_()
        self.activateWindow()

    def contextMenuEvent(self, event):
        pass

    def set_dark(self, dark):
        if dark == self.dark:
            return
        super().set_dark(dark)
        if not dark:
            self.setStyleSheet(self.styleSheet() + LIGHT_EXTRA.format(accent=QColor(ACCENT).name()))

    def theme_changed(self):
        self.update()  # переключатели и ✕ берут тему у окна
        if hasattr(self, "cards") and self.isVisible():
            self.refresh_previews()  # превью — в тон окну

    def refresh_widgets(self):
        """«Обновить виджеты»: каждый — на сохранённое место (если оно видно на экранах), показать, если пропал,
        развернуть, если свернулся, заново поставить над рабочим столом и пересчитать стекло."""
        applog.line("обновить виджеты: " + ", ".join(self.instances))
        activity._widgets = None
        for w in list(self.instances.values()):
            try:
                w._rect_cache = None
                if w.isMinimized():
                    w.showNormal()
                elif not w.isVisible() and not w.pinned:
                    w.show()
                w.restore_place()
                w.flat_key = None
                w.last_src = None
                w.setup_capture()
                w.set_rate()
                w.sync_topmost()
                w.rebuild()
                w.update()
            except Exception as err:  # один сломанный — остальные всё равно обновить
                applog.error("main.Catalog.refresh_widgets", err)

    def set_editing(self, on):
        """Режим «Двигать виджеты» (поднять все наверх). Кнопки больше нет (20.11.2026): виджеты — обычные окна,
        таскаются и так; остался только для команды «--cmd edit» / «pin»."""
        activity.editing = on
        for w in list(self.instances.values()):
            w.place()

    def closeEvent(self, event):
        # окно прячется в трей, виджеты остаются; выйти совсем — «Выйти из программы»
        if self.quitting:  # отказ здесь отменил бы выход: процесс остался бы висеть без части виджетов
            super().closeEvent(event)
            return
        event.ignore()
        if activity.editing:
            self.set_editing(False)  # закрыли окно — виджеты обратно под ярлыки
        # последний кадр окна — прозрачный: при следующем показе Windows сперва выводит именно его.
        # Прозрачность применяется только с отрисовкой — поэтому repaint() сразу, до hide()
        self.setWindowOpacity(0.0)
        self.repaint()
        QApplication.processEvents()
        self.hide()
        if self.tray and not self.told_tray:
            self.told_tray = True
            self.tray.showMessage(tr("Виджеты работают"), tr("Окно открывается значком в трее. "
                                  "Выйти совсем — кнопка «Выйти из программы»."), make_icon(), 4000)

    def fit_scroll(self):
        """Высота прокрутки каталога — по числу рядов карточек (меняется, когда мод добавил или убрал карточку)."""
        rows = (len(widgets.ALL) + COLUMNS - 1) // COLUMNS
        avail = (self.screen() or QApplication.primaryScreen()).availableGeometry().height()
        # окно тянется за край (как у обычных программ) — прокрутка растёт вместе с ним; эта высота — только
        # для первого открытия (open)
        self.scroll.setMinimumHeight(196)
        self.scroll_want = min(rows * 208 - 12, avail - 320)

    def mod_changed(self, mid):
        """Мод поставили, обновили, включили, выключили или удалили — каталог меняется сразу, без перезапуска.
        Виджет мода, который был на рабочем столе, после обновления или повторного включения встаёт обратно.
        -> текст ошибки или None."""
        import mods
        key = f"mod_{mid}"
        old = next((c for c in widgets.ALL if c.key == key), None)
        inst = mods.builtin().get(mid) or mods.installed().get(mid)  # встроенный (Блокбаст) или поставленный
        want = inst is not None and mods.is_enabled(mid)
        if old is not None and want and old.mod_info.get("version") == inst["version"] \
                and old.mod_info.get("files") == inst["files"]:
            return None  # уже в каталоге, тот же самый
        if old is not None:
            w = self.instances.pop(key, None)
            if w is not None:
                w.mod_unload = True  # закрываем сами: «visible» остаётся — включат снова, виджет вернётся
                w.close()
            card = self.cards.pop(key, None)
            if card is not None:
                card.preview.release()
                self.grid.remove(card)
                card.deleteLater()
            widgets.ALL.remove(old)
            mods.loaded.pop(mid, None)
        if want:
            cls = mods.load_one(mid, inst)
            if cls is None:
                self.fit_scroll()
                return mods.errors.get(mid) or "не загрузился"
            widgets.ALL.append(cls)
            card = Card(cls, lambda c=cls: self.toggle(c))
            card.setFixedSize(244, 196)
            card.switch.set_quiet(False)
            self.grid.add(card)
            self.cards[key] = card
            if config.section(key).get("visible"):
                try:
                    self.toggle(cls)
                except Exception as err:
                    applog.error("main.mod_changed", err)
                    self.instances.pop(key, None)
                    card.switch.set_quiet(False)
        self.fit_scroll()
        self.apply_sort(animate=False)
        self.refresh_counts()
        return None

    def set_lang(self, name):
        """Язык: сохранить и перезапуститься — подписи меню и списков собираются при запуске."""
        config.section("app")["lang"] = name
        config.save()
        QProcess.startDetached(sys.executable, [os.path.join(ROOT, "main.py"), "--restart", "--section", "settings"])
        self.quit()

    def set_boost(self, on):
        """«Повышенное обновление»: стекло 120 раз в секунду вместо 30 — сохраняется и сразу действует у всех."""
        config.section("app")["boost_refresh"] = bool(on)
        config.save()
        core.GLASS_HZ = 60 if on else 30  # 60 к/с: 120 снимков экрана в секунду ели 160% ядра
        glass.DESK_MAX_AGE = 0.02 if on else 0.06  # кадр стола под обоями-сценой — чаще
        self.boost_warn.setVisible(bool(on))
        for w in list(self.instances.values()):
            w.interval = None  # set_rate заново посчитает интервал по новой частоте
            w.set_rate()
        self.set_rate()

    def set_app_flag(self, key, on):
        config.section("app")[key] = bool(on)
        config.save()

    def set_game_pause(self, on):
        config.section("app")["game_pause"] = on
        config.save()
        for w in activity.widgets():  # прямо во время игры (виджет «поверх окон» на втором мониторе) — сразу
            w.update()

    def set_theme_all(self, name):
        """Тема сразу у всех виджетов (и у выключенных — когда включишь, будет такая же)."""
        config.section("app")["theme"] = name
        for cls in widgets.ALL:
            config.section(cls.key)["theme"] = name
        for base, nums in self.copy_list().items():
            for n in nums:
                config.section(f"{base}_{n}")["theme"] = name
        self.cfg["theme"] = name  # и сам каталог (у него тоже стекло) — иначе над светлыми обоями он белый
        config.save()
        for w in [self, *self.instances.values(), *self.sets.values()]:
            w.last_src = None
            w.flat_key = None
            w.rebuild()
        self.refresh_previews()

    def set_acrylic(self, on):
        config.section("app")["acrylic"] = on
        config.save()
        for w in list(self.instances.values()):
            w.apply_backdrop(w.dark)  # выключили — убрать размытие и скругление окна
            w.flat_key = None
            if w.isVisible():
                w.setup_capture()  # живое стекло из снимков или тонировка поверх акрила

    def set_glass(self, key, value):
        """Заливка / размытие / замутнение стекла: виджеты и превью перерисовываются сразу."""
        label, text, unit = self.glass_labels[key]
        label.setText(f"{text} {value}{unit}".strip())
        config.section("app")[key] = value
        config.save()
        for w in list(self.instances.values()):
            if w.pinned:
                w.push()
            elif w.flat_mode():
                w.update_flat()
            else:  # живой акрил: тот же снимок, но перерисовать с новыми настройками
                w.last_src = None
                w.rebuild()
        self.refresh_previews()

    def set_streams_auto(self, on):
        config.section("app")["streams_auto"] = bool(on)
        config.save()
        for w in QApplication.topLevelWidgets():
            if isinstance(w, DesktopWidget) and w.isVisible():
                w.setup_capture()

    def set_on_screenshots(self, on):
        config.section("app")["on_screenshots"] = on
        config.save()
        for w in QApplication.topLevelWidgets():
            if isinstance(w, DesktopWidget) and w.isVisible():
                w.setup_capture()

    # ---------- виджеты ----------

    def toggle(self, cls):
        w = self.instances.get(cls.key)
        if w:
            # «выключен» запоминаем только здесь, по клику: при выключении Windows окна закрывает система —
            # если писать это при закрытии окна, утром не откроется ни один виджет
            config.section(cls.key)["visible"] = False
            config.save()
            w.close()
            return
        w = self.spawn(cls)
        if self.isVisible() and hasattr(w, "first_setup"):  # включили руками — сразу спросить настройку
            w.first_setup()
        for switch in self.switches(cls.key):
            if not switch.isChecked():  # включили не кликом (при запуске) — без анимации
                switch.set_quiet(True)
        self.refresh_counts()

    def set_sort(self, mode):
        config.section("app")["catalog_sort"] = mode
        config.save()
        self.apply_sort()
        self.scroll.verticalScrollBar().setValue(0)  # к началу — видно, как легло

    def apply_sort(self, animate=True):
        """Порядок карточек: «Обычный» — как в widgets.ALL, «А–Я» — по названию (на языке программы),
        «Включённые» — сначала те, что на рабочем столе (у фото и гифок — хоть один из набора), дальше по алфавиту."""
        mode = config.section("app").get("catalog_sort", "default")
        order = list(widgets.ALL)

        def name(c):
            return c.title.casefold().replace("ё", "е")

        def on(c):
            keys = self.set_keys(c.key) if c.key in widgets.COPYABLE else [c.key]
            return any(k in self.instances for k in keys)
        if mode == "az":
            order.sort(key=name)
        elif mode == "on":
            order.sort(key=lambda c: (not on(c), name(c)))
        cards = [self.cards[c.key] for c in order if c.key in self.cards]
        if cards != self.grid.items:
            self.grid.reorder(cards, animate=animate and self.isVisible())
        self.refresh_previews()

    def switches(self, key):
        """Переключатели виджета: карточка в каталоге и плитка в окне набора (у копий — только она)."""
        out = [self.cards[key].switch] if key in self.cards else []
        base = key.rsplit("_", 1)[0] if key not in widgets.COPYABLE else key
        sw = self.sets.get(base)
        if sw is not None and key in sw.cards:
            out.append(sw.cards[key].switch)
        return out

    def open_set(self, base):
        sw = self.sets.get(base)
        if sw is None:
            sw = self.sets[base] = SetWindow(self, base)
            self.refresh_counts()
        sw.open()

    def set_keys(self, base):
        return [base] + [f"{base}_{n}" for n in self.copy_list().get(base, [])]
    def spawn(self, cls):
        w = cls(on_closed=self.closed)
        self.instances[cls.key] = w
        w.place()  # под ярлыки (или под окна, если идут живые обои)
        config.section(cls.key)["visible"] = True
        config.save()
        return w

    # ---------- копии (несколько фото, несколько гифок) ----------

    def copy_list(self):
        raw = config.section("app").get("copies")
        raw = raw if isinstance(raw, dict) else {}
        return {b: [n for n in v if isinstance(n, int) and n > 1] for b, v in raw.items()
                if b in widgets.COPYABLE and isinstance(v, list)}

    def add_copy(self, base, near=None):
        """Ещё один виджет «Фото» / «Гифка»: свой ключ (photo_2…) и свои настройки, ставится рядом с исходным."""
        copies = self.copy_list()
        nums = copies.setdefault(base, [])
        n = max([1] + nums) + 1
        nums.append(n)
        config.section("app")["copies"] = copies
        cls = widgets.copy_class(base, n)
        config.data.pop(cls.key, None)  # остатки от удалённой копии с тем же номером — не нужны
        sec = config.section(cls.key)
        sec["theme"] = config.section(base).get("theme", config.section("app").get("theme", "auto"))
        near = near or self.instances.get(base)
        if near is not None and near.isVisible():
            sec["x"], sec["y"] = near.x() + near.card().width() + core.GAP, near.y()
        w = self.spawn(cls)
        if near is not None:
            w.keep_on_screen()
        if base in self.sets:
            self.sets[base].add_card(cls.key)  # плитка в окне набора — уже включённой
        self.refresh_counts()
        return w  # пустой — сам показывает «Добавить фото / гифку», ничего не спрашиваем

    def remove_copy(self, key):
        """«Удалить этот виджет» у копии (меню виджета или «×» на карточке): убрать и забыть её настройки."""
        base = key.rsplit("_", 1)[0]
        copies = self.copy_list()
        if base not in copies:
            return
        copies[base] = [n for n in copies[base] if f"{base}_{n}" != key]
        config.section("app")["copies"] = {b: v for b, v in copies.items() if v}
        config.section(key)["visible"] = False
        cls = widgets.COPYABLE.get(base)
        if hasattr(cls, "release_cfg"):  # папка: перенесённые со стола ярлыки — обратно на стол, не в никуда
            cls.release_cfg(config.section(key))
        w = self.instances.get(key)
        if w is not None:
            w.close()
        if base in self.sets:
            self.sets[base].remove_card(key)
        config.data.pop(key, None)
        config.save()
        self.refresh_counts()

    def refresh_counts(self):
        """Карточки фото и гифок: что в каждом виджете и сколько таких виджетов включено."""
        if not getattr(self, "cards", None):
            return
        for base, cls in widgets.COPYABLE.items():
            keys = self.set_keys(base)
            on = sum(1 for k in keys if k in self.instances)
            texts = {k: cls.summary(config.section(k)) for k in keys}
            card = self.cards.get(base)
            if card is not None:
                if len(keys) > 1:
                    card.text.set_text(tr("В наборе {} · включено {}").format(len(keys), on))
                else:
                    card.text.set_text(texts[base])
                if card.set_btn is not None and getattr(card.set_btn, "badge", 0) != len(keys):
                    card.set_btn.badge = len(keys)
                    card.set_btn.update()
            if base in self.sets:
                self.sets[base].set_counts(texts, on, len(keys))
        self.gallery_sync()

    # ---------- галерея (раздел «Виджеты») ----------

    def build_gallery(self, page_lay):
        """Список слева, сцена по центру, настройки справа, полоса «на рабочем столе» внизу."""
        self.rows = {}
        self._gal_keys = None
        self._gal_state = None
        self._set_key = None
        first = config.section("app").get("catalog_pick")
        self.picked = next((c for c in widgets.ALL if c.key == first), widgets.ALL[0])
        body = QHBoxLayout()
        body.setSpacing(14)
        left = QVBoxLayout()
        left.setSpacing(8)
        self.search = QLineEdit(placeholderText=tr("Найти виджет"), clearButtonEnabled=True)
        self.search.setFixedWidth(262)
        self.search.textChanged.connect(self.filter_list)
        left.addWidget(self.search)
        # слева — список по группам
        self.list_box = QWidget()
        self.list_lay = QVBoxLayout(self.list_box)
        self.list_lay.setContentsMargins(0, 0, 6, 0)
        self.list_lay.setSpacing(2)
        list_scroll = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
        list_scroll.setWidget(self.list_box)
        list_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        list_scroll.setStyleSheet(SCROLL_STYLE)
        list_scroll.viewport().setAutoFillBackground(False)
        list_scroll.setFixedWidth(270)
        self.list_scroll = list_scroll
        left.addWidget(list_scroll, 1)
        # список и центр — каждый в своей стеклянной панели (как карточки справа)
        list_panel, lay = pagekit.glass_panel((8, 10, 4, 10))
        lay.addLayout(left)
        body.addWidget(list_panel)
        # по центру — сцена и под ней название, описание, кнопки
        center = QVBoxLayout()
        center.setSpacing(12)
        center.addStretch(1)  # сцена, название и кнопки — одним блоком по центру по высоте
        self.stage = StageBox(self.picked)
        center.addWidget(self.stage)
        head = QHBoxLayout()
        head.setSpacing(10)
        self.pick_title = QLabel()
        self.pick_title.setStyleSheet("font-size: 22px; font-weight: 600;")
        head.addWidget(self.pick_title)
        self.pick_chip = QLabel()
        head.addWidget(self.pick_chip, alignment=Qt.AlignVCenter)
        head.addStretch()
        center.addLayout(head)
        self.pick_desc = QLabel(objectName="dim", wordWrap=True)
        self.pick_desc.setStyleSheet("font-size: 13px;")
        center.addWidget(self.pick_desc)
        facts = QHBoxLayout()
        facts.setSpacing(10)
        self.facts = [FactTile() for _ in range(4)]
        for t in self.facts:
            facts.addWidget(t)
        facts.addStretch()
        center.addLayout(facts)
        btns = QHBoxLayout()
        btns.setSpacing(10)
        self.btn_add = PillButton(tr("Добавить на рабочий стол"), accent=True)
        self.btn_add.setFixedHeight(40)
        self.btn_add.clicked.connect(lambda: self.toggle(self.picked))
        self.btn_where = PillButton(tr("Показать где"))
        self.btn_where.setFixedHeight(40)
        self.btn_where.clicked.connect(self.show_where)
        self.btn_remove = PillButton(tr("Убрать со стола"))
        self.btn_remove.setFixedHeight(40)
        self.btn_remove.clicked.connect(lambda: self.toggle(self.picked))
        self.btn_set = PillButton(tr("Набор и копии"))
        self.btn_set.setFixedHeight(40)
        self.btn_set.setToolTip(tr("Набор: все такие виджеты, добавить ещё один"))
        self.btn_set.clicked.connect(lambda: self.open_set(self.picked.key))
        for b in (self.btn_add, self.btn_where, self.btn_remove, self.btn_set):
            btns.addWidget(b)
        btns.addStretch()
        center.addLayout(btns)
        center.addStretch(1)
        center_panel, lay = pagekit.glass_panel((18, 16, 18, 16))
        lay.addLayout(center)
        body.addWidget(center_panel, 1)
        # справа — настройки выбранного
        self.opts_box = QWidget()
        self.opts_lay = QVBoxLayout(self.opts_box)
        self.opts_lay.setContentsMargins(0, 0, 6, 0)
        self.opts_lay.setSpacing(12)
        opts_scroll = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
        opts_scroll.setWidget(self.opts_box)
        opts_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        opts_scroll.setStyleSheet(SCROLL_STYLE)
        opts_scroll.viewport().setAutoFillBackground(False)
        opts_scroll.setFixedWidth(350)
        body.addWidget(opts_scroll)
        page_lay.addLayout(body, 1)
        # внизу — что сейчас на рабочем столе
        strip = QHBoxLayout()
        strip.setSpacing(8)
        strip.addWidget(QLabel(tr("Сейчас на рабочем столе"), objectName="dim"))
        self.strip_box = QWidget()
        self.strip_lay = QHBoxLayout(self.strip_box)
        self.strip_lay.setContentsMargins(0, 0, 0, 0)
        self.strip_lay.setSpacing(6)
        strip_scroll = HScroll(widgetResizable=True, frameShape=QFrame.NoFrame)
        strip_scroll.setWidget(self.strip_box)
        strip_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        strip_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        strip_scroll.setStyleSheet(SCROLL_STYLE)
        strip_scroll.viewport().setAutoFillBackground(False)
        strip_scroll.setFixedHeight(46)
        strip.addWidget(strip_scroll, 1)
        refresh = PillButton(tr("Обновить виджеты"))
        refresh.setToolTip(tr("Виджеты съехали, пропали или зависли (например, после игры) — вернуть их\n"
                              "на свои места, показать и перерисовать стекло. Ничего не сбрасывается."))
        refresh.clicked.connect(self.refresh_widgets)
        strip.addWidget(refresh)
        page_lay.addLayout(strip)
        self.gallery_sync()

    def make_mods_pane(self):
        """«Моды»: у модов-виджетов на сцене — настоящее превью (StageBox), как в разделе «Виджеты»."""
        pane = self.mods_pane = page_mods.ModsPane(Switch, PillButton, self.mod_changed, Segmented)
        pane.live_factory = StageBox
        pane.on_live = lambda: QTimer.singleShot(0, self.refresh_previews)
        if pane.sel_key is not None:  # мод уже выбран при сборке — показать его превью
            pane.select(pane.sel_key)
        return pane

    def build_settings_pane(self, groups):
        """«Настройки» в духе галереи: слева группы, по центру — виджет со стеклом по текущим настройкам
        (меняешь ползунки — меняется он), справа — карточка выбранной группы (те же переключатели, что были)."""
        pane = pagekit.ThreePane(options_width=500)  # ползунки стекла с подписями шире обычной колонки
        # на сцене — «Вода»: превью — снимок, и часы на нём стояли бы на времени снимка
        sample = next((c for c in widgets.ALL if c.key == "water"), widgets.ALL[0])
        self.settings_stage = StageBox(sample)
        head = pagekit.Head()
        pane.center.addStretch(1)
        pane.center.addWidget(self.settings_stage)
        pane.center.addWidget(head)
        pane.center.addStretch(1)
        descs = {tr("Стекло виджетов"): tr("Так выглядят виджеты с текущим стеклом и темой — двигай ползунки справа."),
                 tr("Запуск и работа"): tr("Запуск с Windows, игровой режим, стримы и скриншоты."),
                 tr("Рабочий стол"): tr("Как виджеты стоят на рабочем столе."),
                 tr("Программа"): tr("Язык и выход из программы.")}
        looks = {tr("Запуск и работа"): ("#34c759", "power"), tr("Рабочий стол"): ("#2f6bff", "grid"),
                 tr("Программа"): ("#8e8e9a", "gear"), tr("Стекло виджетов"): ("#36c6ff", "drop")}
        subs = {tr("Запуск и работа"): tr("Windows, игры, стримы"), tr("Рабочий стол"): tr("Закрепить, магнит"),
                tr("Программа"): tr("Язык, выход"), tr("Стекло виджетов"): tr("Тема, акрил, размытие")}
        rows = []

        def choose(i):
            for j, (row, card) in enumerate(rows):
                row.set_state(selected=(i == j))
                card.setVisible(i == j)
            title = rows[i][0].title
            head.set(title, None, descs.get(title, ""))
            config.section("app")["settings_pick"] = i

        for card in groups:
            title = card.layout().itemAt(0).widget().text()
            color, glyph = looks.get(title, ("#8e8e9a", "gear"))
            row = pagekit.ListRow(title, subs.get(title), pagekit.tile_icon(color, glyph))
            row.clicked.connect(lambda _=False, i=len(rows): choose(i))
            pane.list_lay.addWidget(row)
            pane.opts_lay.addWidget(card)
            rows.append((row, card))
        pane.list_lay.addStretch()
        # о программе — под списком: сборка, ошибка, поддержка
        about, lay = pagekit.options_card("Liquid Desktop")
        build = updater.local_build()
        note = QLabel(tr("Сборка {}").format(build) if build else tr("Запущено из исходников"), objectName="dim")
        note.setStyleSheet("font-size: 12px;")
        lay.addWidget(note)
        for text, fn in ((tr("Сообщить о баге"), bugreport.report_telegram), (tr("Поддержать автора"), bugreport.support)):
            b = PillButton(text)
            b.clicked.connect(lambda _=False, f=fn: f())
            lay.addWidget(b)
        pane.list_lay.addWidget(about)
        pane.opts_lay.addStretch()
        pick = config.section("app").get("settings_pick", len(rows) - 1)  # по умолчанию — «Стекло виджетов»
        choose(pick if isinstance(pick, int) and 0 <= pick < len(rows) else len(rows) - 1)
        return pane

    def scroll_to_pick(self):
        row = self.rows.get(self.picked.key) if hasattr(self, "rows") else None
        if row is not None:  # выбранный в списке — на виду
            self.list_scroll.ensureWidgetVisible(row, 0, 60)

    def is_on(self, cls):
        keys = self.set_keys(cls.key) if cls.key in widgets.COPYABLE else [cls.key]
        return any(k in self.instances for k in keys)

    def pick(self, cls):
        """Выбрать виджет в списке: сцена, кнопки и настройки — его."""
        self.picked = cls
        config.section("app")["catalog_pick"] = cls.key
        self.stage.preview.set_cls(cls)
        self._set_key = None
        self.gallery_sync()
        # превью — сразу: очередь превью ждёт конца прокрутки списка и шага таймера (до 2 с пустой сцены)
        QTimer.singleShot(0, lambda: self.stage.preview.refresh(bool(self.dark)))
        self.refresh_previews()

    def gallery_sync(self):
        """Список, кнопки, полоса и настройки — по тому, что сейчас включено. Зовётся часто (refresh_counts):
        перестраивает только то, что поменялось."""
        if not hasattr(self, "list_lay"):
            return
        if self.picked not in widgets.ALL:  # мод выключили — выбрать первый
            self.picked = widgets.ALL[0]
            self.stage.preview.set_cls(self.picked)
        keys = tuple(c.key for c in widgets.ALL)
        if keys != self._gal_keys:
            self._gal_keys = keys
            while self.list_lay.count():
                item = self.list_lay.takeAt(0)
                if item.widget():
                    item.widget().deleteLater()
            self.rows = {}
            self.group_heads = []  # (подпись, название группы, классы группы)
            self.group_of = {}
            for name, items in widget_groups():
                head = GroupHead(name)
                self.list_lay.addWidget(head)
                self.group_heads.append((head, name, items))
                for cls in items:
                    self.group_of[cls.key] = name
                    row = self.rows[cls.key] = WidgetRow(cls)
                    row.clicked.connect(lambda _=False, c=cls: self.pick(c))
                    self.list_lay.addWidget(row)
            self.list_lay.addStretch()
            self.filter_list(self.search.text())
        for key, row in self.rows.items():
            on, sel = self.is_on(row.cls), row.cls is self.picked
            if (on, sel) != (row.on, row.selected):
                row.on, row.selected = on, sel
                row.update()
        for head, name, items in self.group_heads:  # «3 / 11»: на столе из группы
            head.set_counts(sum(1 for c in items if self.rows[c.key].on), len(items))
        cls = self.picked
        on = self.is_on(cls)
        inst = self.instances.get(cls.key)
        state = (cls.key, on, id(inst), tuple(sorted(self.instances)), skins.version)
        if state == self._gal_state:
            return
        self._gal_state = state
        self.pick_title.setText(cls.title)
        self.pick_desc.setText(cls.description)
        self.fill_facts(cls, inst)
        acc = QColor(skins.ACCENT).lighter(130).name()
        self.pick_chip.setText(f"<span style='color:{acc}'>●</span> " + (tr("На столе") if on else tr("Не на столе")))
        copyable = cls.key in widgets.COPYABLE
        self.btn_add.setVisible(inst is None)
        self.btn_where.setVisible(inst is not None)
        self.btn_remove.setVisible(inst is not None)
        self.btn_set.setVisible(copyable)
        self.fill_strip()
        if self._set_key != (cls.key, id(inst)):
            self._set_key = (cls.key, id(inst))
            self.fill_options(cls, inst)

    def filter_list(self, text):
        """Поиск по названию и описанию; группы без совпадений прячутся целиком."""
        q = text.strip().casefold().replace("ё", "е")
        for head, name, items in getattr(self, "group_heads", []):
            any_shown = False
            for c in items:
                hit = not q or q in f"{c.title} {c.description}".casefold().replace("ё", "е")
                self.rows[c.key].setVisible(hit)
                any_shown |= hit
            head.setVisible(any_shown)

    def fill_facts(self, cls, inst):
        """Плитки под сценой: размер в клетках сетки, группа, копии или автор мода, сколько уже на столе."""
        shapes = getattr(cls, "SHAPES", {}) or {}
        cfg = config.section(cls.key)
        wh = None
        if shapes:
            wh = shapes[cfg.get("shape") if cfg.get("shape") in shapes else next(iter(shapes))][1]
        elif inst is not None:
            wh = (inst.card().width(), inst.card().height())
        else:
            wh = getattr(self.stage.preview, "card_wh", None) if self.stage.preview.cls is cls else None
        facts = []
        if wh:
            cells = lambda v: max(1, round((v + core.GAP) / (core.CELL + core.GAP)))  # noqa: E731
            facts.append((f"{cells(wh[0])}×{cells(wh[1])}", tr("Размер")))
        facts.append((self.group_of.get(cls.key, ""), tr("Группа")))
        info = getattr(cls, "mod_info", None)
        if info:
            facts.append((info.get("author", "") or "—", tr("Автор мода")))
        elif cls.key in widgets.COPYABLE:
            keys = self.set_keys(cls.key)
            facts.append((str(len(keys)), tr("Копий в наборе")))
        n = len(self.instances)
        facts.append((str(n), tr("Всего на столе")))
        for tile, fact in zip(self.facts, facts + [None] * len(self.facts)):
            tile.setVisible(fact is not None)
            if fact is not None:
                tile.set(*fact)

    def fill_strip(self):
        while self.strip_lay.count():
            item = self.strip_lay.takeAt(0)
            if item.widget():
                item.widget().deleteLater()
        order = {c.key: i for i, c in enumerate(widgets.ALL)}
        for key in sorted(self.instances, key=lambda k: (order.get(k.rsplit("_", 1)[0], order.get(k, 999)), k)):
            w = self.instances[key]
            base = next((c for c in widgets.ALL if c.key == key), None) \
                or widgets.COPYABLE.get(key.rsplit("_", 1)[0])
            if base is None:
                continue
            text = w.title if key == base.key else f"{base.title} {key.rsplit('_', 1)[1]}"
            chip = IconChip(base.copy_of or base.key, text)
            chip.clicked.connect(lambda _=False, c=base: self.pick(c))
            self.strip_lay.addWidget(chip)
        if not self.instances:
            self.strip_lay.addWidget(QLabel(tr("пока пусто — выбери виджет слева и добавь"), objectName="dim"))
        self.strip_lay.addStretch()

    def fill_options(self, cls, inst):
        """Настройки выбранного виджета — то, что было в меню по правому клику, но прямо в каталоге."""
        while self.opts_lay.count():
            item = self.opts_lay.takeAt(0)
            if item.widget():
                item.widget().deleteLater()
        cfg = config.section(cls.key)
        shapes = getattr(cls, "SHAPES", {}) or {}
        if len(shapes) >= 2:
            card, lay = section_card(tr("Вид"))
            cur = cfg.get("shape") if cfg.get("shape") in shapes else next(iter(shapes))
            seg = Segmented([(n, t) for n, (t, _) in shapes.items()], cur)
            seg.changed.connect(lambda n, c=cls: self.set_widget_shape(c, n))
            lay.addWidget(seg)
            self.opts_lay.addWidget(card)
        if inst is not None and inst.resizable() and inst.base:
            card, lay = section_card(tr("Размер"))
            cur = min(DesktopWidget.SIZES, key=lambda k: abs(k - inst.scale()))
            seg = Segmented([(str(k), f"{k * 100:.0f}") for k in DesktopWidget.SIZES], str(cur))
            seg.changed.connect(lambda v, w=inst: w.set_scale(float(v)))
            lay.addWidget(seg)
            note = QLabel(tr("в процентах · на виджете: Ctrl + колесо мыши"), objectName="dim")
            note.setStyleSheet("font-size: 12px;")
            lay.addWidget(note)
            self.opts_lay.addWidget(card)
        card, lay = section_card(tr("Стекло"))
        cur = cfg.get("theme", config.section("app").get("theme", "auto"))
        seg = Segmented([("auto", tr("Авто")), ("light", tr("Светлое")), ("dark", tr("Тёмное"))],
                        cur if cur in ("auto", "light", "dark") else "auto")
        seg.changed.connect(lambda n, c=cls: self.set_widget_glass(c, n))
        lay.addWidget(seg)
        self.opts_lay.addWidget(card)
        # свои пункты виджета (город погоды, норма воды, вход в Spotify…) — из его меню
        self._own_menu = None
        if inst is not None:
            menu = QMenu(self)
            try:
                inst.add_actions(menu)
            except Exception as err:
                applog.error(f"main.fill_options {cls.key}", err)
            acts = [a for a in menu.actions() if not a.isSeparator() and a.text()]
            if acts:
                self._own_menu = menu
                card, lay = section_card(cls.title)
                for a in acts:
                    lay.addWidget(self.action_row(a))
                self.opts_lay.addWidget(card)
        else:
            note = QLabel(tr("Остальные настройки появятся, когда виджет будет на рабочем столе."),
                          objectName="dim", wordWrap=True)
            note.setStyleSheet("font-size: 12px; padding: 0 4px;")
            self.opts_lay.addWidget(note)
        self.opts_lay.addWidget(self.hints_card(cls, inst))
        group = self.group_of.get(cls.key)
        mates = [c for name, items in widget_groups() if name == group for c in items if c is not cls]
        if mates:  # соседи по группе — перейти к ним одним нажатием
            card, lay = section_card(tr("Ещё в группе «{}»").format(group))
            grid = QGridLayout()
            grid.setSpacing(6)
            for i, c in enumerate(mates[:8]):
                chip = IconChip(c.copy_of or c.key, c.title)
                chip.setMinimumWidth(0)
                chip.setMaximumWidth(150)
                chip.clicked.connect(lambda _=False, c=c: self.pick(c))
                grid.addWidget(chip, i // 2, i % 2)
            lay.addLayout(grid)
            self.opts_lay.addWidget(card)
        self.opts_lay.addStretch()

    def hints_card(self, cls, inst):
        """«Как пользоваться»: что умеет именно этот виджет на рабочем столе (по тому, что он переопределяет)."""
        card, lay = section_card(tr("Как пользоваться"))
        hints = [tr("Перетащи мышью — магнит выровняет по соседям"), tr("Правый клик — меню виджета")]
        if cls.double_click is not DesktopWidget.double_click:
            hints.append(tr("Двойной клик — открыть то, что показывает"))
        if cls.swiping is not DesktopWidget.swiping:
            hints.append(tr("Свайп вбок — листать"))
        if inst is not None and inst.resizable():
            hints.append(tr("Ctrl + колесо мыши — размер"))
        acc = QColor(skins.ACCENT).lighter(130).name()
        for h in hints:
            lab = QLabel(f"<span style='color:{acc}'>●</span>&nbsp; {h}", wordWrap=True)
            lab.setStyleSheet("font-size: 12px;")
            lay.addWidget(lab)
        return card

    def action_row(self, a):
        """Пункт меню виджета как строка настроек: подменю — кнопка со списком, галочка — переключатель,
        простой пункт — кнопка."""
        text = a.text().replace("&", "")
        if a.menu() is not None:
            b = PillButton(text + "  ▾")
            b.clicked.connect(lambda _=False, m=a.menu(), btn=b: m.exec(btn.mapToGlobal(QPoint(0, btn.height() + 4))))
            return b
        if a.isCheckable():
            row = QWidget()
            h = QHBoxLayout(row)
            h.setContentsMargins(0, 0, 0, 0)
            lab = QLabel(text, wordWrap=True)
            h.addWidget(lab, 1)
            sw = Switch()
            sw.set_quiet(a.isChecked())
            sw.clicked.connect(lambda _=False, act=a: act.trigger())
            h.addWidget(sw)
            row.setEnabled(a.isEnabled())
            return row
        if not a.isEnabled():  # подсказка в меню (серый пункт) — просто текст
            lab = QLabel(text, objectName="dim", wordWrap=True)
            lab.setStyleSheet("font-size: 12px;")
            return lab
        b = PillButton(text)
        b.clicked.connect(lambda _=False, act=a: (act.trigger(), self.after_action()))
        return b

    def after_action(self):
        """Пункт виджета что-то поменял (вид, город…) — превью и настройки обновить."""
        self._set_key = None
        QTimer.singleShot(300, self.gallery_sync)
        QTimer.singleShot(300, self.refresh_previews)

    def set_widget_shape(self, cls, name):
        inst = self.instances.get(cls.key)
        if inst is not None:
            inst.set_shape(name)
        else:
            config.section(cls.key)["shape"] = name
            config.save()
        self._set_key = None
        self.gallery_sync()
        self.refresh_previews()

    def set_widget_glass(self, cls, name):
        inst = self.instances.get(cls.key)
        if inst is not None:
            inst.set_theme(name)
        else:
            config.section(cls.key)["theme"] = name
            config.save()
        self.refresh_previews()

    def show_where(self):
        """Где этот виджет: мигнуть им три раза (прозрачностью окна) — видно, даже если рядом много других."""
        w = self.instances.get(self.picked.key)
        if w is None or not w.isVisible():
            return
        steps = [0.25, 1.0, 0.25, 1.0, 0.25, 1.0]
        for i, op in enumerate(steps):
            QTimer.singleShot(180 * i, lambda o=op, w=w: w.setWindowOpacity(o) if w.isVisible() else None)

    def closed(self, w):
        if self.quitting:
            return
        if config.section(w.key).get("visible") and not getattr(w, "mod_unload", False):
            # не сам пользователь (он сперва снимает visible) и не выключенный на ходу мод
            # кто закрыл виджет — в widgets.log: ловим случай, когда виджеты выключаются сами
            print(f"закрыт виджет {w.key}; стек:", file=sys.stderr)
            traceback.print_stack(limit=6, file=sys.stderr)
        if self.instances.get(w.key) is w:
            self.instances.pop(w.key)
        # удалить окно сейчас и здесь, в главном потоке; иначе последняя ссылка может остаться
        # у фонового потока (снимок экрана, погода), и окно удалится оттуда — это вылет
        w.deleteLater()
        if getattr(w, "mod_unload", False):  # мод перезагрузили на ходу — карточка уже новая, её не трогать
            return
        for switch in self.switches(w.key):  # копию могли удалить — плитки уже нет
            if switch.isChecked():
                switch.toggle()
        self.refresh_counts()

    def report_bug(self, button):
        bugreport.report_telegram()

    def quit(self):
        self.quitting = True
        QApplication.quit()


class AddTile(QWidget):
    """Плитка «Добавить» в окне набора: пунктирная рамка, круглый «+» цвета акцента, подпись."""

    def __init__(self, title, text, on_click):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover)
        self.title, self.text, self.on_click = title, text, on_click
        self.setFixedSize(244, 196)

    def enterEvent(self, event):
        self.update()

    def leaveEvent(self, event):
        self.update()

    def mousePressEvent(self, event):
        event.accept()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton and self.rect().contains(event.position().toPoint()):
            self.on_click()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        dark = bool(self.window().dark)
        hover = self.underMouse()
        th = glass.CATALOG_THEMES[dark]
        r = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        p.setBrush(css_color(th["cardhover" if hover else "card"]))
        pen = QPen(QColor(255, 255, 255, 90 if dark else 210), 1.4, Qt.DashLine)
        pen.setDashPattern([5, 4])
        p.setPen(pen)
        p.drawRoundedRect(r, 20, 20)
        c = QPointF(r.center().x(), r.center().y() - 22)
        rad = 26 if hover else 24
        accent = QColor(ACCENT)
        glow = QColor(accent)
        glow.setAlpha(60 if hover else 35)
        p.setPen(Qt.NoPen)
        p.setBrush(glow)
        p.drawEllipse(c, rad + 8, rad + 8)
        p.setBrush(accent)
        p.drawEllipse(c, rad, rad)
        p.setPen(QPen(QColor("white"), 2.6, Qt.SolidLine, Qt.RoundCap))
        p.drawLine(c + QPointF(-9, 0), c + QPointF(9, 0))
        p.drawLine(c + QPointF(0, -9), c + QPointF(0, 9))
        f = QFont("Segoe UI")
        f.setPixelSize(15)
        f.setWeight(QFont.DemiBold)
        p.setFont(f)
        p.setPen(QColor(th["fg"]))
        p.drawText(QRectF(r.left(), c.y() + 36, r.width(), 22), Qt.AlignCenter, self.title)
        f.setPixelSize(12)
        f.setWeight(QFont.Normal)
        p.setFont(f)
        p.setPen(QColor(th["dim"]))
        p.drawText(QRectF(r.left() + 16, c.y() + 58, r.width() - 32, 34), Qt.AlignHCenter | Qt.AlignTop | Qt.TextWordWrap,
                   self.text)


class SetWindow(DesktopWidget):
    """Набор «Фото» или «Гифок»: все такие виджеты плитками (живое превью, переключатель, удалить)
    и плитка «Добавить». Открывается кнопкой с квадратиками на карточке в каталоге."""
    key = "sets"
    title = tr("Набор")
    keep_bottom = False

    def jelly_ok(self):
        return False  # окно с кнопками, как каталог: см. Catalog.jelly_ok
    shadow_ready = Signal(object, object)
    TEXTS = {"photo": (tr("Фото"), tr("Каждая фоторамка — отдельный виджет: свои фото, размер и место"),
                       tr("Добавить фоторамку"), tr("Ещё один виджет со своими фото")),
             "gif": (tr("Гифки"), tr("Каждая гифка — отдельный виджет: свои гифки, размер и место"),
                     tr("Добавить гифку"), tr("Ещё один виджет со своими гифками")),
             "folder": (tr("Папки"), tr("Каждая папка — отдельный виджет: свои ярлыки, размер и место"),
                        tr("Добавить папку"), tr("Ещё одна папка со своими ярлыками"))}
    HINTS = {"photo": tr("Правый клик по виджету на столе — его фото, интервал и «Листать: кликом или свайпом»"),
             "gif": tr("Правый клик по виджету на столе — его гифки, интервал и «Листать: кликом или свайпом»"),
             "folder": tr("Перетащи ярлыки и файлы на папку на столе; правый клик — размер, название, добавить")}

    def __init__(self, catalog, base):
        super().__init__()
        self.catalog, self.kind = catalog, base
        self.setWindowTitle(self.TEXTS[base][0])
        self.setWindowIcon(make_icon())
        self.shadow_ready.connect(self.on_shadow)
        self.cards = {}
        lay = QVBoxLayout(self)
        lay.setContentsMargins(22, 18, 18, 22)
        lay.setSpacing(14)
        head = QHBoxLayout()
        titles = QVBoxLayout()
        titles.setSpacing(0)
        title = QLabel(self.TEXTS[base][0])
        title.setStyleSheet("font-size: 26px; font-weight: 600;")
        self.sub = QLabel("", objectName="dim")
        self.sub.setStyleSheet("font-size: 12px;")
        titles.addWidget(title)
        titles.addWidget(self.sub)
        head.addLayout(titles)
        head.addStretch()
        close = TitleButton("close")
        close.setToolTip(tr("Закрыть"))
        close.clicked.connect(self.close)
        head.addWidget(close, alignment=Qt.AlignTop)
        lay.addLayout(head)
        self.grid = FlowGrid(244, 196, 12, right=6)
        self.grid.setAttribute(Qt.WA_TranslucentBackground)
        self.scroll = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
        self.scroll.setWidget(self.grid)
        self.scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.scroll.setStyleSheet(SCROLL_STYLE)
        self.scroll.viewport().setAutoFillBackground(False)
        self.scroll.setFixedWidth(3 * 256 - 12 + 6 + 10)
        lay.addWidget(self.scroll)
        hint = QLabel(self.HINTS[base], objectName="dim")
        hint.setStyleSheet("font-size: 12px;")
        lay.addWidget(hint)
        _, _, add_title, add_text = self.TEXTS[base]
        self.add_tile = AddTile(add_title, add_text, lambda: catalog.add_copy(base))
        self.grid.add(self.add_tile)
        for key in catalog.set_keys(base):
            self.add_card(key)
        self.preview_timer = QTimer(self, interval=2000, timeout=self.refresh_previews)
        self.update_size()

    # окно — как каталог: сплошное стекло, своя тень, есть на панели задач
    apply_flags = Catalog.apply_flags
    flat_mode = Catalog.flat_mode
    make_shadow = Catalog.make_shadow
    on_shadow = Catalog.on_shadow
    auto_dark = Catalog.__dict__["auto_dark"]  # тема «Авто» (по умолчанию): без этого окно набора падало при открытии

    def update_flat(self):
        self.cfg["theme"] = self.catalog.cfg.get("theme", "auto")  # тема — та же, что у каталога
        Catalog.update_flat(self)

    def contextMenuEvent(self, event):
        pass

    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.close()

    def add_card(self, key):
        if key in widgets.COPYABLE:
            cls = widgets.COPYABLE[key]
        else:
            base, n = key.rsplit("_", 1)
            cls = widgets.copy_class(base, int(n))
        card = Card(cls, lambda c=cls: self.catalog.toggle(c), None,
                    None if key == self.kind else (lambda k=key: self.catalog.remove_copy(k)))
        card.setFixedSize(244, 196)
        self.grid.add(card, len(self.grid.items) - 1)  # плитка «Добавить» — всегда последняя
        self.cards[key] = card
        card.switch.set_quiet(key in self.catalog.instances)
        self.update_size()
        if self.isVisible():
            QTimer.singleShot(0, lambda: card.preview.refresh(bool(self.dark)))
        return card

    def remove_card(self, key):
        card = self.cards.pop(key, None)
        if card is not None:
            card.preview.release()
            self.grid.remove(card)
            card.deleteLater()
            self.update_size()

    def update_size(self):
        rows = (len(self.grid.items) + 2) // 3
        self.scroll.setFixedHeight(min(rows, 2) * 208 - 12)
        self.adjustSize()

    def set_counts(self, texts, on, total):
        for key, text in texts.items():
            if key in self.cards:
                self.cards[key].text.set_text(text)
        self.sub.setText(tr("На рабочем столе {} из {}").format(on, total))

    def refresh_previews(self):
        for card in self.cards.values():
            card.preview.refresh(bool(self.dark))

    def open(self):
        """Над каталогом, по центру его окна."""
        self.adjustSize()
        anchor = self.catalog if self.catalog.isVisible() and not self.catalog.isMinimized() else None
        center = anchor.frameGeometry().center() if anchor else self.screen().availableGeometry().center()
        self.move(center - self.rect().center())
        if not self.isVisible():
            self.setWindowOpacity(0.0)
        if self.isMinimized():
            self.showNormal()
        self.show()
        self.raise_()
        self.activateWindow()

    def showEvent(self, event):
        super().showEvent(event)
        QTimer.singleShot(300, self.refresh_previews)
        self.preview_timer.start()

    def hideEvent(self, event):
        self.preview_timer.stop()
        for card in self.cards.values():
            card.preview.release()
        self.glass_img = self.last_src = None
        self.flat_key = None
        super().hideEvent(event)

    def closeEvent(self, event):
        event.ignore()  # не удалять — просто спрятать до следующего раза
        self.hide()


LOG_PATH = os.path.join(ROOT, "widgets.log")
SERVER = "DesktopWidgets-Liquid"
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"


def setup_log():
    """Всё, что пошло не так, — в widgets.log (окна консоли нет, иначе не увидеть): см. applog.py."""
    log = applog.setup(LOG_PATH, "Виджеты", f"язык {LANG}")
    applog.line("виджеты на столе: " + bugreport.visible_widgets())
    return log


_INSTANCE = None


def claim_instance(name):
    """Именованный мьютекс — сразу при старте, до загрузки: сервер-сокет первая копия поднимает только через несколько
    секунд, и при входе в Windows вторая копия (Планировщик + запись Run) успевала проскочить проверку — на столе
    оказывалось по два виджета и острова друг на друге. True — мы первые. Мьютекс живёт, пока жив процесс."""
    global _INSTANCE
    if _EARLY:  # мьютекс уже взят в начале файла (запуск из автозапуска)
        return True
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateMutexW.restype = ctypes.c_void_p
    k.CreateMutexW.argtypes = [ctypes.c_void_p, ctypes.c_bool, ctypes.c_wchar_p]
    _INSTANCE = k.CreateMutexW(None, False, name)
    return ctypes.get_last_error() != 183  # ERROR_ALREADY_EXISTS


def already_running():
    """Уже запущено? Тогда передать той копии команду: по умолчанию «открыть окно»;
    main.py --cmd snap — показать виджеты снимкам экрана на несколько секунд; --cmd edit / pin — «Двигать» / «Готово»."""
    cmd = sys.argv[sys.argv.index("--cmd") + 1] if "--cmd" in sys.argv else "show"
    if "--tray" in sys.argv and "--cmd" not in sys.argv:
        # автозапуск: Планировщик и запись Run могут запустить нас дважды — вторая копия окно не открывает
        cmd = "ping"
    first = claim_instance(MUTEX)
    # другая копия ещё загружается — её сервер появится позже: команду ждём до 20 с, автозапуск просто выходит
    tries = 1 if first or cmd == "ping" else 40
    for _ in range(tries):
        sock = QLocalSocket()
        sock.connectToServer(SERVER)
        if sock.waitForConnected(300):
            sock.write(cmd.encode())
            sock.waitForBytesWritten(300)
            return True
        if tries > 1:
            time.sleep(0.2)
    return not first


def autostart_enabled():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            winreg.QueryValueEx(k, "DesktopWidgets")
            return True
    except OSError:
        return False


def set_autostart(on):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as k:
        if on:
            pyw = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
            winreg.SetValueEx(k, "DesktopWidgets", 0, winreg.REG_SZ,
                              f'"{pyw}" "{os.path.join(ROOT, "main.py")}" --tray')  # при входе — без окна
        else:
            try:
                winreg.DeleteValue(k, "DesktopWidgets")
            except OSError:
                pass
    # schtasks — отдельный процесс, ~0.2 с: в фоне, запуск программы не ждёт
    threading.Thread(target=_logon_task, args=(on,), daemon=True).start()


TASK_NAME = "LiquidDesktop Widgets"
MUTEX = r"Local\LiquidDesktop.Widgets"


def _logon_task(on):
    """Задача Планировщика «при входе» — основной автозапуск. Запись Run Windows запускает с задержкой после входа
    (тестер: «виджеты при запуске Windows появляются поздно»), задачу — сразу. Run остаётся запасным: запустит
    вторую копию — та увидит первую и тихо выйдет (already_running с --tray). Права админа не нужны: задача —
    только для своего пользователя. Не вышло — остаётся Run, как раньше."""
    import subprocess
    from xml.sax.saxutils import escape
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    try:
        if not on:
            subprocess.run(["schtasks", "/Delete", "/TN", TASK_NAME, "/F"], capture_output=True, timeout=15,
                           creationflags=flags)
            return
        user = escape(f"{os.environ.get('USERDOMAIN', '')}\\{os.environ.get('USERNAME', '')}".lstrip("\\"))
        pyw = escape(os.path.join(os.path.dirname(sys.executable), "pythonw.exe"))
        main_py = escape(os.path.join(ROOT, "main.py"))
        xml = f"""<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Liquid Desktop: widgets at sign-in</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType>
    <RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><Enabled>true</Enabled></Settings>
  <Actions Context="Author"><Exec><Command>{pyw}</Command><Arguments>"{main_py}" --tray</Arguments>
    <WorkingDirectory>{escape(ROOT)}</WorkingDirectory></Exec></Actions>
</Task>"""
        import tempfile
        path = os.path.join(tempfile.gettempdir(), "liquid_desktop_task.xml")
        with open(path, "w", encoding="utf-16") as f:
            f.write(xml)
        r = subprocess.run(["schtasks", "/Create", "/TN", TASK_NAME, "/XML", path, "/F"], capture_output=True,
                           timeout=15, creationflags=flags)
        try:
            os.remove(path)
        except OSError:
            pass
        if r.returncode != 0:
            applog.warn(f"автозапуск: задача Планировщика не создана (код {r.returncode}) — остаётся запись Run")
    except Exception as err:
        applog.error("main._logon_task", err)


ISLAND_SERVER = "DynamicIsland-Fluid"


def island_launch():
    """Как запускать динамический остров — из его же записи автозапуска: (pythonw, main.py) или строка — почему не запускать.
    Записи нет — автозапуск острова выключен; есть файл «stopped» рядом — остров закрыли через «Выход»."""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            cmd = winreg.QueryValueEx(k, "DynamicIsland")[0]
    except OSError:
        return "нет записи автозапуска острова"
    parts = [p.strip('"') for p in cmd.split('" "')]
    if len(parts) < 2 or not os.path.isfile(parts[0]) or not os.path.isfile(parts[1]):
        return "в записи автозапуска не найден файл: " + cmd
    if os.path.exists(os.path.join(os.path.dirname(parts[1]), "stopped")):
        return "остров закрыт через «Выход» (файл stopped)"
    return parts[0], parts[1]


def island_alive():
    return ipc.alive(ISLAND_SERVER)  # без ожидания в главном потоке (см. ipc.py)


def watch_island(app):
    """Windows иногда пропускает остров при входе (в журнале Shell-Core его запуска нет вовсе, а виджеты — есть),
    и после падения он тоже не вернётся сам. Виджеты стартуют надёжно — они и поднимают остров. Два промаха подряд
    (минута), чтобы не влезть в перезапуск острова при смене языка."""
    misses = [0]
    last = [None]

    def note(state):
        if state != last[0]:  # в журнал — только смена состояния, без спама раз в 30 с
            last[0] = state
            print("сторож острова:", state, flush=True)

    def check():
        launch = island_launch()
        if isinstance(launch, str):
            note("не поднимаю: " + launch)
            misses[0] = 0
            return
        if island_alive():
            note("остров работает")
            misses[0] = 0
            return
        note("остров не отвечает")
        misses[0] += 1
        if misses[0] >= 2:
            misses[0] = 0
            ok = QProcess.startDetached(launch[0], [launch[1]], os.path.dirname(launch[1]))
            print("остров не запущен — запускаю:", "да" if ok else "не вышло", flush=True)
    timer = QTimer(app, interval=30_000, timeout=check)
    timer.start()
    QTimer.singleShot(15_000, check)
    return timer


def apply_cfg(text):
    """Команда динамического острова (папка «остров» рядом с виджетами): поменять раздел настроек и перерисовать его виджет."""
    try:
        data = json.loads(text)
        sec = config.section(data["section"])
        for k, v in data["set"].items():
            if v is None:
                sec.pop(k, None)
            else:
                sec[k] = v
    except (ValueError, KeyError, TypeError, AttributeError):
        return
    config.save()
    if data["section"] == "app" and "skin" in data["set"]:  # тема оформления — у всех виджетов сразу
        core.set_skin(data["set"]["skin"] or "liquid")
        return
    for w in QApplication.topLevelWidgets():
        if getattr(w, "key", None) == data["section"]:
            if hasattr(w, "done_at"):
                w.done_at = None
            w.update()


def main():
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID(APP_ID)
    app = QApplication(sys.argv)
    app.setApplicationDisplayName(tr("Виджеты"))
    app.setWindowIcon(make_icon())
    if "--restart" in sys.argv:  # перезапуск (смена языка): подождать, пока прошлая копия закроется
        for _ in range(50):
            probe = QLocalSocket()
            probe.connectToServer(SERVER)
            if not probe.waitForConnected(100):
                break
            probe.abort()
            time.sleep(0.1)
        for _ in range(50):  # и пока не отпустит мьютекс (процесс ещё завершается)
            if claim_instance(MUTEX):
                break
            ctypes.windll.kernel32.CloseHandle(ctypes.c_void_p(_INSTANCE))
            time.sleep(0.1)
    elif already_running():
        return
    setup_log()  # после проверки: вторая копия (просит открыть окно и выходит) журнал не трогает
    _app = config.section("app")
    skins.apply(_app.get("skin", "liquid"), _app.get("custom_skin"), skins.glow_size_of(_app, _app.get("skin", "liquid")))
    core.GLASS_HZ = 60 if _app.get("boost_refresh") else 30  # «Повышенное обновление»: 60 к/с
    glass.DESK_MAX_AGE = 0.02 if _app.get("boost_refresh") else 0.06
    applog.log_screens(app)
    app.setQuitOnLastWindowClosed(False)
    app.setFont(QFont("Segoe UI", 10))
    core.accent_palette()  # ползунки — цветом темы
    try:
        import mods  # включённые моды — в каталог рядом со своими виджетами
        widgets.ALL.extend(mods.load_widgets())
    except Exception as _err:
        applog.error("main.mods", _err)
    catalog = Catalog()
    if autostart_enabled():
        set_autostart(True)  # обновить запись автозапуска до текущей (с --tray)

    # вторая копия программы просит открыть каталог
    QLocalServer.removeServer(SERVER)
    server = QLocalServer(app)
    def on_connection():
        """Подключения идут постоянно (остров проверяет нас раз в 3 с): сокет обязательно удалить, иначе у каждого
        остаётся 3 дескриптора Windows и память; и ждать данные нельзя в главном потоке — читаем по готовности."""
        while server.hasPendingConnections():
            sock = server.nextPendingConnection()
            parts = []

            def finish(sock=sock, parts=parts):
                parts.append(bytes(sock.readAll()))
                on_command(b"".join(parts))
                parts.clear()  # disconnected приходит и после abort/ошибки: команду выполнить один раз
                sock.deleteLater()

            sock.readyRead.connect(lambda sock=sock, parts=parts: parts.append(bytes(sock.readAll())))
            sock.disconnected.connect(finish)
            if sock.state() != QLocalSocket.ConnectedState:  # клиент успел отключиться раньше, чем мы подписались
                finish()

    def on_command(data):
        # пусто — только проверили, что мы запущены, окно не открываем; вторая копия шлёт «show» явно
        cmd = data.decode(errors="ignore").strip()
        if not cmd:
            return
        if cmd == "snap":
            activity.on_screenshot()
        elif cmd == "ping":  # динамический остров проверяет, запущены ли виджеты
            pass
        elif cmd.startswith("cfg "):  # остров меняет таймер / «Фокус»: {"section", "set": {ключ: значение, None — убрать}}
            apply_cfg(cmd[4:])
        elif cmd.startswith("theme ") and cmd[6:] in ("auto", "dark", "light"):  # тема стекла всех виджетов (проверки)
            catalog.set_theme_all(cmd[6:])
        elif cmd in ("snowfall on", "snowfall off"):  # проверки: падающий снег на паузу и обратно (замер нагрузки)
            import snow
            snow.paused = cmd.endswith("off")
            snow.refresh()
        elif cmd in ("edit", "pin"):
            catalog.set_editing(cmd == "edit")
        elif cmd.startswith("section "):  # остров: «Настройки…» — открыть общее окно на его разделе
            catalog.open()
            catalog.show_section(cmd.split(" ", 1)[1])
        else:
            catalog.open()

    server.newConnection.connect(on_connection)
    server.listen(SERVER)
    watch_island(app)

    # погода для пилюли острова: виджет «Погода» на столе обновляет её сам, без него — раз в 15 минут здесь
    def weather_for_island():
        if config.section("weather").get("city") and not any(w.key == "weather" for w in activity.widgets()):
            sections.update_snapshot()
    weather_timer = QTimer(app, interval=15 * 60 * 1000, timeout=weather_for_island)
    weather_timer.start()
    QTimer.singleShot(20_000, weather_for_island)
    if "--cmd" in sys.argv and sys.argv[sys.argv.index("--cmd") + 1] == "edit":
        QTimer.singleShot(1500, lambda: catalog.set_editing(True))  # перезапуск в режиме «Двигать»

    tray = QSystemTrayIcon(make_icon(), app)
    tray.setToolTip(tr("Виджеты"))
    menu = QMenu()
    menu.addAction(tr("Открыть"), catalog.open)
    core.skin_menu(menu)
    menu.addAction(tr("Обновить виджеты"), catalog.refresh_widgets)
    menu.addAction(tr("Сообщить об ошибке"), lambda: bugreport.report_zip(tray))
    menu.addAction(tr("Сообщить на GitHub"), bugreport.report)
    menu.addAction(tr("Поддержать автора"), bugreport.support)
    sep = menu.addSeparator()
    menu.addAction(tr("Выход"), catalog.quit)
    tray.setContextMenu(menu)
    tray.activated.connect(lambda reason: catalog.open() if reason == QSystemTrayIcon.Trigger else None)
    tray.show()
    catalog.tray = tray
    if glass.boot_seconds() < 300:
        # запуск вместе с Windows: панель задач бывает ещё не готова, и значок не появлялся вовсе —
        # поставить его ещё раз, когда вход в систему закончится
        for delay in (15000, 60000):
            QTimer.singleShot(delay, lambda: (tray.hide(), tray.show()))
    # проверка обновлений: без неё (0.4.2–0.4.3) установленные копии не узнавали о новых версиях
    catalog.updater = updater.Updater(tray, menu, sep, catalog.quit, catalog.update_btn)

    def on_game(playing):
        tray.setToolTip(tr("Виджеты — игровой режим: всё на паузе")
                        if playing and config.section("app").get("game_pause", True) else tr("Виджеты"))
        print("игра на весь экран:",
              f"началась ({glass.foreground_class()})" if playing else "закончилась", flush=True)
    activity.on_game = on_game
    try:  # снег на рабочем столе (тема «Ёлка»): сам решает, когда падать
        import snow
        snow.start()
    except Exception as e:
        applog.error("snow.start", e)

    # как обычное приложение: при запуске открывается окно; автозапуск с Windows — тихо, в трей
    if "--tray" not in sys.argv:
        catalog.open()
    if "--section" in sys.argv[:-1]:  # остров открывает свои настройки, а виджеты ещё не были запущены
        catalog.show_section(sys.argv[sys.argv.index("--section") + 1])
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
