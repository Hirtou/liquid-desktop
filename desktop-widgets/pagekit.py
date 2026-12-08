"""Каркас разделов каталога в духе «галереи» (набросок «Б», 08.12.2026): слева список, по центру сцена-превью,
справа настройки выбранного. Раздел «Виджеты» (main.py) устроен так же; Остров, Погода, Темы, Моды и
Настройки собираются из этих же кусков, чтобы выглядеть соседними экранами одной программы.

Переключатели и сегменты (Switch, Segmented, PillButton) живут в main.py — сюда их передают, импортировать
main отсюда нельзя (main импортирует разделы)."""
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QFontMetricsF, QPainter, QPainterPath, QPen, QPixmap, QRadialGradient
from PySide6.QtWidgets import QAbstractButton, QFrame, QHBoxLayout, QLabel, QScrollArea, QVBoxLayout, QWidget

import glass
import skins
from core import GlassFrame

LIST_W = 270      # ширина списка слева
OPTIONS_W = 350   # ширина колонки настроек справа

SCROLL_STYLE = """
QScrollArea, QScrollArea > QWidget > QWidget { background: transparent; }
QScrollBar:vertical { background: transparent; width: 6px; margin: 4px 0; }
QScrollBar::handle:vertical { background: rgba(128,128,140,110); border-radius: 3px; min-height: 40px; }
QScrollBar::handle:vertical:hover { background: rgba(128,128,140,170); }
QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page { height: 0; background: none; }
"""  # тот же, что в main.py


def css_color(text):
    """«rgba(255,255,255,20)» / «#rrggbb» из glass.THEMES -> QColor."""
    text = text.strip()
    if text.startswith("rgba("):
        r, g, b, a = (int(float(v)) for v in text[5:-1].split(","))
        return QColor(r, g, b, a)
    return QColor(text)


def scroll_column(width=None):
    """Прозрачная вертикальная прокрутка с колонкой внутри. -> (прокрутка, раскладка колонки)."""
    box = QWidget()
    lay = QVBoxLayout(box)
    lay.setContentsMargins(0, 0, 6, 0)
    lay.setSpacing(12)
    area = QScrollArea(widgetResizable=True, frameShape=QFrame.NoFrame)
    area.setWidget(box)
    area.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
    area.setStyleSheet(SCROLL_STYLE)
    area.viewport().setAutoFillBackground(False)
    if width:
        area.setFixedWidth(width)
    return area, lay


def clear(lay):
    """Убрать всё из раскладки (виджеты — удалить, вложенные раскладки — тоже очистить)."""
    while lay.count():
        item = lay.takeAt(0)
        if item.widget() is not None:
            item.widget().deleteLater()
        elif item.layout() is not None:
            clear(item.layout())


class ThreePane(QWidget):
    """Раздел: список слева (self.list_lay), сцена по центру (self.center), настройки справа (self.opts_lay).
    Сцену и подписи под ней раздел кладёт в self.center сам."""

    def __init__(self, list_width=LIST_W, options_width=OPTIONS_W):
        super().__init__()
        self.setAttribute(Qt.WA_TranslucentBackground)
        body = QHBoxLayout(self)
        body.setContentsMargins(0, 0, 0, 0)
        body.setSpacing(14)
        self.list_area, self.list_lay = scroll_column(list_width)
        self.list_lay.setSpacing(2)
        self.list_panel, lay = glass_panel((8, 10, 4, 10))
        lay.addWidget(self.list_area)
        body.addWidget(self.list_panel)
        self.center = QVBoxLayout()
        self.center.setSpacing(12)
        self.center_panel, lay = glass_panel((18, 16, 18, 16))
        lay.addLayout(self.center)
        body.addWidget(self.center_panel, 1)
        self.opts_area, self.opts_lay = scroll_column(options_width)
        body.addWidget(self.opts_area)


def glass_panel(margins):
    """Общая стеклянная панель вокруг целой области раздела (список, центр): «одно стекло обхватывает
    всю область» (пользователь, 08.12.2026). -> (панель, её раскладка)."""
    panel = GlassFrame(objectName="card")
    lay = QVBoxLayout(panel)
    lay.setContentsMargins(*margins)
    lay.setSpacing(10)
    return panel, lay


def group_label(text):
    """Подпись группы в списке слева (мелко, приглушённо)."""
    head = QLabel(text, objectName="dim")
    head.setStyleSheet("font-size: 12px; font-weight: 600; padding: 10px 10px 4px 10px;")
    return head


class ListRow(QAbstractButton):
    """Строка списка слева: значок (картинка или своя рисовалка), название, мелкая подпись, справа —
    точка «включено» или короткий текст. Выбранная — подсвечена цветом акцента.
    icon: QPixmap или функция icon(painter, QRectF) (рисует сама)."""

    def __init__(self, title, sub=None, icon=None):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.title, self.sub, self.icon = title, sub, icon
        self.on = False          # точка справа
        self.trail = None        # короткий текст справа (вместо точки), например «2.0.1»
        self.selected = False
        self.setAttribute(Qt.WA_Hover)
        self.setFixedHeight(52 if sub else 40)
        self.f_title = QFont("Segoe UI")
        self.f_title.setPixelSize(14)
        self.f_sub = QFont("Segoe UI")
        self.f_sub.setPixelSize(11)

    def set_state(self, on=None, selected=None, trail=None):
        changed = False
        for name, val in (("on", on), ("selected", selected), ("trail", trail)):
            if val is not None and getattr(self, name) != val:
                setattr(self, name, val)
                changed = True
        if changed:
            self.update()

    def paintEvent(self, event):
        dark = bool(getattr(self.window(), "dark", True))
        th = glass.CATALOG_THEMES[dark]
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        if self.selected:
            c = QColor(skins.ACCENT)
            c.setAlpha(70 if dark else 55)
            p.setPen(Qt.NoPen)
            p.setBrush(c)
            p.drawRoundedRect(r, 12, 12)
        elif self.underMouse():
            p.setPen(Qt.NoPen)
            p.setBrush(css_color(th["card"]))
            p.drawRoundedRect(r, 12, 12)
        x = 12
        icon_r = QRectF(x, (self.height() - 22) / 2, 22, 22)
        if isinstance(self.icon, QPixmap):
            p.drawPixmap(icon_r, self.icon, QRectF(self.icon.rect()))
            x += 32
        elif callable(self.icon):
            p.save()
            self.icon(p, icon_r)
            p.restore()
            x += 32
        right = 26 if (self.on or self.trail) else 10
        if self.trail:
            right = QFontMetricsF(self.f_sub).horizontalAdvance(self.trail) + 18
        width = self.width() - x - right
        p.setFont(self.f_title)
        p.setPen(QColor(th["fg"]))
        if self.sub:
            p.drawText(QRectF(x, 7, width, 20), Qt.AlignLeft | Qt.AlignVCenter,
                       QFontMetricsF(self.f_title).elidedText(self.title, Qt.ElideRight, width))
            p.setFont(self.f_sub)
            p.setPen(QColor(th["dim"]))
            p.drawText(QRectF(x, 27, width, 18), Qt.AlignLeft | Qt.AlignVCenter,
                       QFontMetricsF(self.f_sub).elidedText(self.sub, Qt.ElideRight, width))
        else:
            p.drawText(QRectF(x, 0, width, self.height()), Qt.AlignLeft | Qt.AlignVCenter,
                       QFontMetricsF(self.f_title).elidedText(self.title, Qt.ElideRight, width))
        if self.trail:
            p.setFont(self.f_sub)
            p.setPen(QColor(skins.ACCENT).lighter(140) if dark else QColor(skins.ACCENT))
            p.drawText(QRectF(self.width() - right, 0, right - 10, self.height()),
                       Qt.AlignRight | Qt.AlignVCenter, self.trail)
        elif self.on:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(skins.ACCENT).lighter(130) if dark else QColor(skins.ACCENT))
            p.drawEllipse(QPointF(self.width() - 18, self.height() / 2), 4, 4)
        p.end()


class Stage(QWidget):
    """Сцена по центру: скруглённый «кусочек обоев» (мягкие цветные пятна) и на нём то, что рисует раздел.
    Раздел наследует и переопределяет paint_content(p, rect, dark); фон — готовой картинкой на размер и тему."""

    RADIUS = 18

    def __init__(self, min_h=300):
        super().__init__()
        self.setMinimumHeight(min_h)
        self._bg_key, self._bg = None, None

    def background(self, dark):
        dpr = self.devicePixelRatioF()
        key = (self.size().toTuple(), dark, dpr)
        if key != self._bg_key:
            self._bg_key = key
            pix = QPixmap(max(1, int(self.width() * dpr)), max(1, int(self.height() * dpr)))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            p = QPainter(pix)
            p.setRenderHint(QPainter.Antialiasing)
            r = QRectF(self.rect())
            path = QPainterPath()
            path.addRoundedRect(r, self.RADIUS, self.RADIUS)
            p.setClipPath(path)
            p.fillRect(r, QColor(34, 30, 58) if dark else QColor(232, 228, 240))
            blobs = ((0.18, 0.30, QColor(242, 107, 77)), (0.80, 0.25, QColor(77, 140, 255)),
                     (0.55, 0.90, QColor(190, 90, 242))) if dark else \
                ((0.15, 0.25, QColor(255, 140, 107)), (0.85, 0.30, QColor(90, 178, 255)),
                 (0.55, 0.90, QColor(250, 204, 77)))
            for bx, by, col in blobs:
                g = QRadialGradient(QPointF(r.width() * bx, r.height() * by), max(r.width(), r.height()) * 0.42)
                c0 = QColor(col)
                c0.setAlpha(210)
                c1 = QColor(col)
                c1.setAlpha(0)
                g.setColorAt(0, c0)
                g.setColorAt(1, c1)
                p.fillRect(r, g)
            p.end()
            self._bg = pix
        return self._bg

    def paintEvent(self, event):
        dark = bool(getattr(self.window(), "dark", True))
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
        p.drawPixmap(0, 0, self.background(dark))
        self.paint_content(p, QRectF(self.rect()), dark)
        p.end()

    def paint_content(self, p, rect, dark):
        """Что на сцене (переопределяется)."""


def glass_card(p, rect, radius=26, dark=True, tint=None):
    """Стеклянная карточка на сцене (набросок виджета/капсулы): полупрозрачная заливка, кромка темы и объём.
    tint — QColor поверх (цвет темы оформления), необязательно."""
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    p.fillPath(path, QColor(28, 30, 40, 175) if dark else QColor(250, 250, 252, 170))
    if tint is not None:
        p.fillPath(path, tint)
    skins.bevel(p, path, rect, dark, 0.8)
    pen, width = skins.rim_pen(rect, dark)
    p.setPen(QPen(pen, width))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)


def options_card(title, sub=None):
    """Карточка группы настроек справа: заголовок, подпись и место под содержимое. -> (карточка, раскладка)."""
    card = GlassFrame(objectName="card")
    lay = QVBoxLayout(card)
    lay.setContentsMargins(16, 12, 16, 14)
    lay.setSpacing(10)
    head = QLabel(title)
    head.setStyleSheet("font-size: 14px; font-weight: 600;")
    lay.addWidget(head)
    if sub:
        s = QLabel(sub, objectName="dim", wordWrap=True)
        s.setStyleSheet("font-size: 12px;")
        lay.addWidget(s)
    return card, lay


def option_row(text, control, note=None, tip=None):
    """Строка настройки: слева название (и мелко пояснение), справа контрол. -> виджет строки."""
    row = QWidget()
    h = QHBoxLayout(row)
    h.setContentsMargins(0, 0, 0, 0)
    h.setSpacing(10)
    box = QVBoxLayout()
    box.setSpacing(1)
    label = QLabel(text, wordWrap=True)
    box.addWidget(label)
    if note:
        n = QLabel(note, objectName="dim", wordWrap=True)
        n.setStyleSheet("font-size: 11px;")
        box.addWidget(n)
    h.addLayout(box, 1)
    h.addWidget(control, 0, Qt.AlignRight | Qt.AlignVCenter)
    if tip:
        row.setToolTip(tip)
        control.setToolTip(tip)
    return row


class Head(QWidget):
    """Подпись под сценой: крупное название, чип состояния (точка + слово) и строка описания."""

    def __init__(self):
        super().__init__()
        v = QVBoxLayout(self)
        v.setContentsMargins(0, 0, 0, 0)
        v.setSpacing(6)
        h = QHBoxLayout()
        h.setSpacing(10)
        self.title = QLabel()
        self.title.setStyleSheet("font-size: 22px; font-weight: 600;")
        h.addWidget(self.title)
        self.chip = QLabel()
        h.addWidget(self.chip, alignment=Qt.AlignVCenter)
        h.addStretch()
        v.addLayout(h)
        self.desc = QLabel(objectName="dim", wordWrap=True)
        self.desc.setStyleSheet("font-size: 13px;")
        v.addWidget(self.desc)

    def set(self, title, chip=None, desc=""):
        self.title.setText(title)
        if chip:
            acc = QColor(skins.ACCENT).lighter(130).name()
            self.chip.setText(f"<span style='color:{acc}'>●</span> {chip}")
        else:
            self.chip.setText("")
        self.desc.setText(desc)
        self.desc.setVisible(bool(desc))



def tile_icon(color, glyph):
    """Значок строки списка: цветная скруглённая плитка с белым рисунком (как значки виджетов).
    glyph: power (запуск), grid (рабочий стол), gear (программа), drop (стекло). -> рисовалка для ListRow."""
    def draw(p, r):
        import math
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(color))
        p.drawRoundedRect(r, 6, 6)
        p.setPen(QPen(QColor(255, 255, 255), 1.6, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        p.setBrush(Qt.NoBrush)
        c, s = r.center(), r.width() / 22
        if glyph == "power":
            p.drawArc(QRectF(c.x() - 5.5 * s, c.y() - 4.5 * s, 11 * s, 11 * s), 120 * 16, 300 * 16)
            p.drawLine(QPointF(c.x(), c.y() - 6.5 * s), QPointF(c.x(), c.y() - 0.5 * s))
        elif glyph == "grid":
            for dx in (-1, 1):
                for dy in (-1, 1):
                    p.drawRoundedRect(QRectF(c.x() + (dx - 1) * 3.4 * s + (1 if dx > 0 else 0) * 0.8 * s,
                                             c.y() + (dy - 1) * 3.4 * s + (1 if dy > 0 else 0) * 0.8 * s,
                                             5.6 * s, 5.6 * s), 1.4 * s, 1.4 * s)
        elif glyph == "gear":
            for i in range(8):
                a = i * math.pi / 4
                p.drawLine(QPointF(c.x() + math.cos(a) * 4.6 * s, c.y() + math.sin(a) * 4.6 * s),
                           QPointF(c.x() + math.cos(a) * 6.6 * s, c.y() + math.sin(a) * 6.6 * s))
            p.drawEllipse(c, 4.4 * s, 4.4 * s)
            p.drawEllipse(c, 1.6 * s, 1.6 * s)
        elif glyph == "drop":
            path = QPainterPath()
            path.moveTo(c.x(), c.y() - 7 * s)
            path.cubicTo(c.x() + 6 * s, c.y() - 0.5 * s, c.x() + 5 * s, c.y() + 6.5 * s, c.x(), c.y() + 6.5 * s)
            path.cubicTo(c.x() - 5 * s, c.y() + 6.5 * s, c.x() - 6 * s, c.y() - 0.5 * s, c.x(), c.y() - 7 * s)
            p.drawPath(path)
    return draw
