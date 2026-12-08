"""Значки погоды — те же, что у виджета «Погода» (копия из виджетов, чтобы остров не зависел от них).
pixmap(weather_kind(код, день?), размер)."""
import math
from functools import lru_cache

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QLinearGradient, QPainter, QPainterPath, QPen, QPixmap, QRadialGradient

DPR = 2.0  # рисуем в двойном разрешении — чётко и на 150–200% масштабе

SUN_IN, SUN_OUT = QColor("#FFD54A"), QColor("#FFA62B")
MOON_IN, MOON_OUT = QColor("#FFE38A"), QColor("#F7B733")
CLOUD_TOP, CLOUD_BOT = QColor("#FFFFFF"), QColor("#C9D3E3")
DARK_TOP, DARK_BOT = QColor("#B9C2D0"), QColor("#7D889B")
RAIN = QColor("#47A3FF")
BOLT = QColor("#FFC93C")


def weather_kind(code, is_day=True):
    """Код погоды WMO -> вид значка."""
    night = not is_day
    if code == 0:
        return "moon" if night else "sun"
    if code in (1, 2):
        return "moon_cloud" if night else "sun_cloud"
    if code == 3:
        return "cloud"
    if code in (45, 48):
        return "fog"
    if 51 <= code <= 57:
        return "drizzle"
    if 61 <= code <= 67 or 80 <= code <= 82:
        return "rain"
    if 71 <= code <= 77 or code in (85, 86):
        return "snow"
    if code >= 95:
        return "storm"
    return "cloud"


# ---------- кирпичики ----------

def _sun(p, cx, cy, r, rays=True):
    if rays:
        p.setPen(QPen(SUN_OUT, r * 0.16, Qt.SolidLine, Qt.RoundCap))
        for i in range(8):
            a = i * math.pi / 4
            p.drawLine(QPointF(cx + math.cos(a) * r * 1.35, cy + math.sin(a) * r * 1.35),
                       QPointF(cx + math.cos(a) * r * 1.7, cy + math.sin(a) * r * 1.7))
    g = QRadialGradient(QPointF(cx - r * 0.3, cy - r * 0.3), r * 1.3)
    g.setColorAt(0, SUN_IN)
    g.setColorAt(1, SUN_OUT)
    p.setPen(Qt.NoPen)
    p.setBrush(g)
    p.drawEllipse(QPointF(cx, cy), r, r)


def _moon(p, cx, cy, r, stars=True):
    full = QPainterPath()
    full.addEllipse(QPointF(cx, cy), r, r)
    bite = QPainterPath()
    bite.addEllipse(QPointF(cx + r * 0.55, cy - r * 0.45), r * 0.85, r * 0.85)
    g = QLinearGradient(cx - r, cy - r, cx + r, cy + r)
    g.setColorAt(0, MOON_IN)
    g.setColorAt(1, MOON_OUT)
    p.setPen(Qt.NoPen)
    p.setBrush(g)
    p.drawPath(full.subtracted(bite))
    if stars:  # искорки, как у ColorOS
        for sx, sy, s in ((cx + r * 0.95, cy - r * 0.9, r * 0.32), (cx + r * 1.35, cy - r * 0.2, r * 0.2)):
            _sparkle(p, sx, sy, s, MOON_IN)


def _sparkle(p, x, y, s, color):
    path = QPainterPath()
    path.moveTo(x, y - s)
    path.quadTo(x, y, x + s, y)
    path.quadTo(x, y, x, y + s)
    path.quadTo(x, y, x - s, y)
    path.quadTo(x, y, x, y - s)
    p.setPen(Qt.NoPen)
    p.setBrush(color)
    p.drawPath(path)


def _cloud(p, x, y, w, dark=False):
    """Облако: левый бок (x, y) — низ облака, ширина w."""
    h = w * 0.5
    base, left, right = QPainterPath(), QPainterPath(), QPainterPath()
    base.addRoundedRect(QRectF(x, y - h * 0.62, w, h * 0.62), h * 0.31, h * 0.31)
    left.addEllipse(QPointF(x + w * 0.32, y - h * 0.62), w * 0.2, w * 0.2)
    right.addEllipse(QPointF(x + w * 0.6, y - h * 0.7), w * 0.27, w * 0.27)
    path = base.united(left).united(right)  # склеить в один контур, без дырок на пересечениях
    g = QLinearGradient(0, y - h * 1.3, 0, y)
    g.setColorAt(0, DARK_TOP if dark else CLOUD_TOP)
    g.setColorAt(1, DARK_BOT if dark else CLOUD_BOT)
    p.setPen(QPen(QColor(0, 0, 0, 22), w * 0.012))
    p.setBrush(g)
    p.drawPath(path)


def _drops(p, xs, y, length, color=RAIN, width=6):
    p.setPen(QPen(color, width, Qt.SolidLine, Qt.RoundCap))
    for x in xs:
        p.drawLine(QPointF(x, y), QPointF(x - length * 0.35, y + length))


def _flakes(p, xs, y, s):
    p.setPen(QPen(QColor("#8CC4FF"), s * 0.28, Qt.SolidLine, Qt.RoundCap))
    for i, x in enumerate(xs):
        cy = y + (i % 2) * s * 1.2
        for k in range(3):
            a = k * math.pi / 3
            p.drawLine(QPointF(x - math.cos(a) * s, cy - math.sin(a) * s),
                       QPointF(x + math.cos(a) * s, cy + math.sin(a) * s))


def _bolt(p, x, y, s):
    path = QPainterPath()
    pts = [(0.15, 0), (0.65, 0), (0.45, 0.42), (0.8, 0.42), (0.2, 1.1), (0.35, 0.58), (0.0, 0.58)]
    path.moveTo(x + pts[0][0] * s, y + pts[0][1] * s)
    for a, b in pts[1:]:
        path.lineTo(x + a * s, y + b * s)
    path.closeSubpath()
    p.setPen(Qt.NoPen)
    p.setBrush(BOLT)
    p.drawPath(path)


# ---------- погода ----------

def _draw_weather(p, kind):
    if kind == "sun":
        _sun(p, 50, 50, 22)
    elif kind == "moon":
        _moon(p, 44, 54, 28)
    elif kind == "sun_cloud":
        _sun(p, 38, 38, 17)
        _cloud(p, 22, 82, 70)
    elif kind == "moon_cloud":
        _moon(p, 38, 40, 20, stars=False)
        _cloud(p, 22, 82, 70)
    elif kind == "cloud":
        _cloud(p, 10, 76, 80)
    elif kind == "fog":
        _cloud(p, 14, 58, 72)
        p.setPen(QPen(QColor("#AEB8C8"), 6, Qt.SolidLine, Qt.RoundCap))
        for i, (a, b) in enumerate(((18, 70), (28, 84))):
            p.drawLine(QPointF(a, 70 + i * 13), QPointF(b, 70 + i * 13))
    elif kind in ("drizzle", "rain"):
        _cloud(p, 12, 62, 76, dark=kind == "rain")
        _drops(p, (36, 54, 72) if kind == "rain" else (40, 62), 70, 18 if kind == "rain" else 11)
    elif kind == "snow":
        _cloud(p, 12, 60, 76)
        _flakes(p, (34, 52, 70), 76, 7)
    elif kind == "storm":
        _cloud(p, 12, 60, 76, dark=True)
        _bolt(p, 42, 58, 34)
        _drops(p, (30, 76), 70, 12)


@lru_cache(maxsize=128)
def pixmap(kind, size):
    """Значок погоды размером size×size (логические пиксели)."""
    pix = QPixmap(int(size * DPR), int(size * DPR))
    pix.setDevicePixelRatio(DPR)
    pix.fill(Qt.transparent)
    p = QPainter(pix)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(size / 100, size / 100)
    _draw_weather(p, kind)
    p.end()
    return pix
