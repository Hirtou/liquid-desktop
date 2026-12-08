"""Раздел «Моды» в виде «Б» (набросок Mods.dc.html, 08.12.2026): слева список модов (установленные, каталог,
встроенные), по центру сцена-превью выбранного мода, его описание и кнопки, справа — «Проверить моды»,
«Поставить из папки…», состояние каталога, обновления и строка о безопасности.

Вся работа с модами — та же, что в sections.ModsPage (класс наследуется от него): refresh / install / remove /
enable / pick_local / apply не переписаны, здесь только раскладка и рисование."""
import os

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QLinearGradient, QPainter, QPainterPath, QPen, QPixmap
from PySide6.QtWidgets import QHBoxLayout, QLabel, QVBoxLayout, QWidget

import glass
import skins
from core import GlassFrame
from lang import LANG, tr
from pagekit import Head, ListRow, Stage, ThreePane, clear, css_color, glass_card, group_label, options_card
from sections import ModsPage, _BuiltinEntry, _esc, _lang_en


# ---------------------------------------------------------------- значки

def shield(p, r, color):
    """Щит с галочкой (сверка по sha256)."""
    s = r.width() / 24
    path = QPainterPath()
    path.moveTo(r.x() + 12 * s, r.y() + 3 * s)
    path.lineTo(r.x() + 19 * s, r.y() + 6 * s)
    path.lineTo(r.x() + 19 * s, r.y() + 11 * s)
    path.cubicTo(r.x() + 19 * s, r.y() + 15.5 * s, r.x() + 16 * s, r.y() + 19 * s, r.x() + 12 * s, r.y() + 21 * s)
    path.cubicTo(r.x() + 8 * s, r.y() + 19 * s, r.x() + 5 * s, r.y() + 15.5 * s, r.x() + 5 * s, r.y() + 11 * s)
    path.lineTo(r.x() + 5 * s, r.y() + 6 * s)
    path.closeSubpath()
    p.setPen(QPen(color, 1.8 * s, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)
    tick = QPainterPath(QPointF(r.x() + 9 * s, r.y() + 12 * s))
    tick.lineTo(r.x() + 11 * s, r.y() + 14 * s)
    tick.lineTo(r.x() + 15 * s, r.y() + 10 * s)
    p.drawPath(tick)


def shield_pixmap(size, color):
    pix = QPixmap(size * 2, size * 2)
    pix.setDevicePixelRatio(2)
    pix.fill(Qt.transparent)
    p = QPainter(pix)
    p.setRenderHint(QPainter.Antialiasing)
    shield(p, QRectF(0, 0, size, size), color)
    p.end()
    return pix


def _dark(p):
    """Тёмная ли тема у окна, в котором рисуем."""
    dev = p.device()
    return bool(getattr(dev.window(), "dark", True)) if isinstance(dev, QWidget) else True


def _ink(dark):
    return QColor(skins.ACCENT).lighter(150) if dark else QColor(skins.ACCENT)


def folder_icon(p, r):
    """Папка со стрелкой вверх («Поставить из папки…»)."""
    dark = _dark(p)
    s = r.width() / 24
    p.setPen(QPen(_ink(dark), 1.7 * s, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    path = QPainterPath(QPointF(r.x() + 3 * s, r.y() + 6 * s))
    for x, y in ((9, 6), (11, 8), (21, 8), (21, 19), (3, 19)):
        path.lineTo(r.x() + x * s, r.y() + y * s)
    path.closeSubpath()
    p.drawPath(path)
    p.drawLine(QPointF(r.x() + 12 * s, r.y() + 16 * s), QPointF(r.x() + 12 * s, r.y() + 11 * s))
    p.drawLine(QPointF(r.x() + 9.5 * s, r.y() + 13.5 * s), QPointF(r.x() + 12 * s, r.y() + 11 * s))
    p.drawLine(QPointF(r.x() + 14.5 * s, r.y() + 13.5 * s), QPointF(r.x() + 12 * s, r.y() + 11 * s))


def refresh_icon(p, r):
    """Круговая стрелка («Проверить моды»)."""
    dark = _dark(p)
    s = r.width() / 24
    p.setPen(QPen(_ink(dark), 1.7 * s, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    p.setBrush(Qt.NoBrush)
    p.drawArc(QRectF(r.x() + 4 * s, r.y() + 4 * s, 16 * s, 16 * s), 45 * 16, 290 * 16)
    p.drawLine(QPointF(r.x() + 20 * s, r.y() + 4 * s), QPointF(r.x() + 20 * s, r.y() + 9 * s))
    p.drawLine(QPointF(r.x() + 20 * s, r.y() + 9 * s), QPointF(r.x() + 15 * s, r.y() + 9 * s))



def mod_desc(e, en):
    """Описание мода на языке программы: description_<язык>, если автор его дал (у Flappy Bird основное
    описание по-испански, русское — в description_ru), иначе английское или основное."""
    return e.get(f"description_{LANG}") or (e.get("description_en") if en else None) or e.get("description", "")

class ActionRow(ListRow):
    """Кнопка-строка справа (значок, название, подпись) на стеклянной подложке, как в наброске."""

    def paintEvent(self, event):
        dark = bool(getattr(self.window(), "dark", True))
        th = glass.CATALOG_THEMES[dark]
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.setPen(QPen(css_color(th["cardline"]), 1))
        p.setBrush(css_color(th["cardhover"] if self.underMouse() else th["card"]))
        p.drawRoundedRect(r, 14, 14)
        p.end()
        self.underMouse = lambda: False  # подсветку строки списка не рисуем — подложка уже есть
        try:
            super().paintEvent(event)
        finally:
            del self.underMouse


# ---------------------------------------------------------------- сцена

BLOCK_MAP = ("........", "..yy....", "..y...rr", "bb....rr", "b..gg...", "b..gg.cc", "pp....cc", "ppp.yyyy")
BLOCK_PAL = {"r": "#e5484d", "b": "#2f6bff", "y": "#f5c84c", "g": "#34c76f", "p": "#9b6bff", "c": "#36c6ff"}


class ModStage(Stage):
    """Сцена: выбранный мод крупно. Для известных модов — простая картинка игры, для остальных — карточка
    со значком мода (своим png, если он есть в данных мода, иначе плитка с буквой)."""

    def __init__(self):
        super().__init__(min_h=320)
        self.item = None
        self.f_chip = QFont("Segoe UI")
        self.f_chip.setPixelSize(12)
        self.f_name = QFont("Segoe UI")
        self.f_name.setPixelSize(17)
        self.f_name.setWeight(QFont.DemiBold)
        self.f_sub = QFont("Segoe UI")
        self.f_sub.setPixelSize(12)

    def set_item(self, item):
        self.item = item
        self.update()

    def paint_content(self, p, rect, dark):
        it = self.item
        if it is None:
            return
        # плашка «Превью»
        p.setFont(self.f_chip)
        text = tr("Превью")
        w = p.fontMetrics().horizontalAdvance(text) + 20
        chip = QRectF(16, 14, w, 24)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(0, 0, 0, 70))
        p.drawRoundedRect(chip, 12, 12)
        p.setPen(QColor(255, 255, 255, 220))
        p.drawText(chip, Qt.AlignCenter, text)
        scene = {"block_blast": self.block_blast, "flappy_bird": self.flappy, "jelly": self.jelly}.get(it["id"])
        (scene or self.generic)(p, rect, dark, it)

    # --- сцены

    def generic(self, p, rect, dark, it):
        import icons
        card = QRectF(0, 0, 300, 200)
        card.moveCenter(rect.center())
        glass_card(p, card, 28, dark)
        pix = icons.app_icon(it["icon"], 84)
        p.drawPixmap(QRectF(card.x() + 28, card.center().y() - 42, 84, 84), pix, QRectF(pix.rect()))
        th = glass.CATALOG_THEMES[dark]
        x, w = card.x() + 130, card.width() - 150
        p.setFont(self.f_name)
        p.setPen(QColor(th["fg"]))
        p.drawText(QRectF(x, card.center().y() - 30, w, 26), Qt.AlignLeft | Qt.AlignVCenter,
                   p.fontMetrics().elidedText(it["name"], Qt.ElideRight, int(w)))
        p.setFont(self.f_sub)
        p.setPen(QColor(th["dim"]))
        p.drawText(QRectF(x, card.center().y() - 2, w, 20), Qt.AlignLeft | Qt.AlignVCenter,
                   p.fontMetrics().elidedText(it["ver"], Qt.ElideRight, int(w)))
        p.drawText(QRectF(x, card.center().y() + 16, w, 20), Qt.AlignLeft | Qt.AlignVCenter,
                   p.fontMetrics().elidedText(it["author"], Qt.ElideRight, int(w)))

    def block_blast(self, p, rect, dark, it):
        """Поле 8×8 с фигурами и три следующие фигуры (как в наброске)."""
        cell = max(14.0, min(28.0, (rect.height() - 96) / 8 - 3))
        gap = 3
        board = 8 * cell + 7 * gap + 16
        card = QRectF(0, 0, board + 36 + 22 + 90, board + 36)
        card.moveCenter(rect.center() + QPointF(0, 8))
        glass_card(p, card, 30, dark)
        b = QRectF(card.x() + 18, card.y() + 18, board, board)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(10, 12, 24, 140) if dark else QColor(30, 34, 60, 40))
        p.drawRoundedRect(b, 16, 16)

        def block(x, y, size, col):
            r = QRectF(x, y, size, size)
            p.setBrush(QColor(col))
            p.drawRoundedRect(r, size * 0.22, size * 0.22)
            if col != "empty":
                p.setBrush(QColor(255, 255, 255, 70))
                p.drawRoundedRect(QRectF(x + 2, y + 1.5, size - 4, 2.5), 1, 1)

        for row, line in enumerate(BLOCK_MAP):
            for col, k in enumerate(line):
                x = b.x() + 8 + col * (cell + gap)
                y = b.y() + 8 + row * (cell + gap)
                if k in BLOCK_PAL:
                    block(x, y, cell, BLOCK_PAL[k])
                else:
                    p.setBrush(QColor(255, 255, 255, 16) if dark else QColor(0, 0, 0, 14))
                    p.drawRoundedRect(QRectF(x, y, cell, cell), cell * 0.22, cell * 0.22)
        # следующие фигуры
        s = cell * 0.55
        x0 = b.right() + 22
        y = b.y() + 10
        for shape, col in ((("xxx", ".x."), "#9b6bff"), (("xx", "xx"), "#34c76f"), (("xxxx",), "#36c6ff")):
            for r_, line in enumerate(shape):
                for c_, k in enumerate(line):
                    if k == "x":
                        block(x0 + c_ * (s + 2), y + r_ * (s + 2), s, col)
            y += len(shape) * (s + 2) + cell * 0.9

    def flappy(self, p, rect, dark, it):
        """Небо, две трубы и птичка."""
        card = QRectF(0, 0, 420, min(250.0, rect.height() - 70))
        card.moveCenter(rect.center() + QPointF(0, 8))
        glass_card(p, card, 30, dark)
        sky = card.adjusted(14, 14, -14, -14)
        clip = QPainterPath()
        clip.addRoundedRect(sky, 18, 18)
        p.save()
        p.setClipPath(clip)
        g = QLinearGradient(sky.topLeft(), sky.bottomLeft())
        g.setColorAt(0, QColor("#4aa3e8"))
        g.setColorAt(1, QColor("#9fd8ff"))
        p.fillRect(sky, g)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(255, 255, 255, 150))
        for cx, cy, rr in ((0.2, 0.25, 16), (0.27, 0.22, 20), (0.7, 0.18, 14), (0.76, 0.2, 18)):
            p.drawEllipse(QPointF(sky.x() + sky.width() * cx, sky.y() + sky.height() * cy), rr, rr * 0.7)
        ground = QRectF(sky.x(), sky.bottom() - 22, sky.width(), 22)
        p.setBrush(QColor("#7ccf5a"))
        p.drawRect(ground)
        pipe = QColor("#4fbf5a")
        for px, gap_y in ((0.55, 0.42), (0.85, 0.6)):
            x = sky.x() + sky.width() * px
            gy = sky.y() + sky.height() * gap_y
            p.setBrush(pipe)
            p.drawRect(QRectF(x, sky.y(), 34, gy - 38 - sky.y()))
            p.drawRect(QRectF(x, gy + 38, 34, ground.y() - gy - 38))
            p.setBrush(pipe.darker(115))
            p.drawRect(QRectF(x - 4, gy - 50, 42, 12))
            p.drawRect(QRectF(x - 4, gy + 38, 42, 12))
        bird = QPointF(sky.x() + sky.width() * 0.28, sky.y() + sky.height() * 0.5)
        p.setBrush(QColor("#f5c84c"))
        p.drawEllipse(bird, 17, 13)
        p.setBrush(QColor("#f08a3c"))
        beak = QPainterPath(bird + QPointF(13, -2))
        beak.lineTo(bird + QPointF(25, 2))
        beak.lineTo(bird + QPointF(13, 6))
        p.drawPath(beak)
        p.setBrush(QColor("white"))
        p.drawEllipse(bird + QPointF(7, -5), 5, 5)
        p.setBrush(QColor("#222"))
        p.drawEllipse(bird + QPointF(8.5, -5), 2.2, 2.2)
        p.setBrush(QColor(255, 255, 255, 170))
        p.drawEllipse(bird + QPointF(-6, 3), 7, 4)
        p.restore()

    def jelly(self, p, rect, dark, it):
        """Карточка, край которой тянется к курсору, — как работает «Желе»."""
        card = QRectF(0, 0, 230, 170)
        card.moveCenter(rect.center() + QPointF(-30, 8))
        rad = 28
        bulge = 22  # насколько правый край тянется к курсору
        cy, r_ = card.center().y(), card.right()
        path = QPainterPath(QPointF(card.x() + rad, card.y()))
        path.lineTo(r_ - rad, card.y())  # правый бок — одна плавная дуга, выгнутая к курсору
        path.cubicTo(r_ + bulge * 0.35, card.y(), r_ + bulge, cy - 50, r_ + bulge, cy)
        path.cubicTo(r_ + bulge, cy + 50, r_ + bulge * 0.35, card.bottom(), r_ - rad, card.bottom())
        path.lineTo(card.x() + rad, card.bottom())
        path.quadTo(card.x(), card.bottom(), card.x(), card.bottom() - rad)
        path.lineTo(card.x(), card.y() + rad)
        path.quadTo(card.x(), card.y(), card.x() + rad, card.y())
        p.fillPath(path, QColor(28, 30, 40, 175) if dark else QColor(250, 250, 252, 170))
        skins.bevel(p, path, card, dark, 0.8)
        pen, width = skins.rim_pen(card, dark)
        p.setPen(QPen(pen, width))
        p.setBrush(Qt.NoBrush)
        p.drawPath(path)
        # «волны» — колыхание
        p.setPen(QPen(QColor(255, 255, 255, 70 if dark else 120), 2, Qt.SolidLine, Qt.RoundCap))
        for i, off in enumerate((12, 22)):
            x = card.right() + bulge * 0.75 + off
            p.drawArc(QRectF(x - 20, card.center().y() - 22 - i * 6, 20, 44 + i * 12), -50 * 16, 100 * 16)
        # курсор
        tip = QPointF(card.right() + bulge + 54, card.center().y() - 4)
        arrow = QPainterPath(tip)
        for dx, dy in ((0, 22), (6, 17), (10, 26), (14, 24), (10, 16), (17, 16)):
            arrow.lineTo(tip + QPointF(dx, dy))
        arrow.closeSubpath()
        p.setPen(QPen(QColor(0, 0, 0, 160), 1.2))
        p.setBrush(QColor("white"))
        p.drawPath(arrow)
        # значок мода на карточке
        import icons
        pix = icons.app_icon(it["icon"], 64)
        p.drawPixmap(QRectF(card.center().x() - 32, card.center().y() - 32, 64, 64), pix, QRectF(pix.rect()))


# ---------------------------------------------------------------- раздел

def info_tile(value, caption, rich=False):
    """Плитка под сценой: крупное значение и подпись (версия, автор)."""
    card = GlassFrame(objectName="tile")  # плитка внутри центральной панели
    card.setMinimumWidth(130)
    v = QVBoxLayout(card)
    v.setContentsMargins(14, 10, 14, 10)
    v.setSpacing(0)
    val = QLabel(value)
    val.setStyleSheet("font-size: 18px; font-weight: 600;")
    if rich:
        val.setTextFormat(Qt.RichText)
        val.setOpenExternalLinks(True)
    v.addWidget(val)
    cap = QLabel(caption, objectName="dim")
    cap.setStyleSheet("font-size: 12px;")
    v.addWidget(cap)
    return card


class ModsPane(ModsPage):
    """Моды в три колонки. Конструктор — как у ModsPage."""

    def __init__(self, Switch, PillButton, on_change, Segmented=None):
        self._ready = False
        super().__init__(Switch, PillButton, on_change, Segmented)
        # старая раскладка: строку состояния берём себе, остальное (карточки и кнопки) — убрать
        old = self.layout()
        self.status.setParent(None)
        for w in [old.itemAt(i).widget() for i in range(old.count())]:
            if w is not None:
                w.setParent(None)
                w.deleteLater()
        QWidget().setLayout(old)
        self.list = None  # старый список (render у ModsPage) больше не нужен

        # встроенные моды: держим объекты у себя — подписка тумблера живёт, пока жив объект (см. BuiltinModRow)
        import jelly
        import mods
        self.builtins = [(jelly, None)] + [(_BuiltinEntry(self, mid, e), e) for mid, e in mods.builtin().items()]
        self.sel_key = None
        self.rows = {}

        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.pane = ThreePane()
        lay.addWidget(self.pane)

        # центр: сцена, название, плитки, кнопки
        self.stage = ModStage()
        self.pane.center.addWidget(self.stage, 1)
        # мод — виджет (Блокбаст, Flappy Bird)? На сцене — он сам, настоящим превью, как в разделе «Виджеты».
        # Превью собирает main (StageBox): live_factory(cls) -> виджет, on_live — заказать снимок
        self.live = None
        self.live_factory = None
        self.on_live = None
        self.head = Head()
        self.pane.center.addWidget(self.head)
        self.detail = QVBoxLayout()
        self.detail.setSpacing(10)
        self.pane.center.addLayout(self.detail)

        # справа: обновления, каталог (состояние + кнопки), безопасность
        self.upd_card, self.upd_lay = options_card(tr("Обновления"))
        self.pane.opts_lay.addWidget(self.upd_card)
        card, box = options_card(tr("Каталог модов"))
        self.status.setStyleSheet("font-size: 12px;")
        box.addWidget(self.status)
        self.refresh_btn = ActionRow(tr("Проверить моды"), tr("Свежий список с GitHub"), refresh_icon)
        self.refresh_btn.setToolTip(tr("Загрузить свежий список модов с GitHub Liquid Desktop"))
        self.refresh_btn.clicked.connect(self.refresh)
        box.addWidget(self.refresh_btn)
        local = ActionRow(tr("Поставить из папки…"), tr("Папка с mod.json"), folder_icon)
        local.setToolTip(tr("Для проверки присланного мода до публикации: папка с mod.json и кодом мода.\n"
                            "Ставь только то, что сам проверил — мод работает как часть программы."))
        local.clicked.connect(self.pick_local)
        box.addWidget(local)
        self.pane.opts_lay.addWidget(card)
        self.pane.opts_lay.addStretch()
        safe = GlassFrame(objectName="card")
        h = QHBoxLayout(safe)
        h.setContentsMargins(14, 12, 14, 12)
        h.setSpacing(10)
        self.safe_icon = QLabel()
        self.safe_icon.setFixedSize(20, 20)
        h.addWidget(self.safe_icon, alignment=Qt.AlignTop)
        note = QLabel(tr("Дополнения от сообщества. Каждый мод проверил автор Liquid Desktop, скачивается он "
                         "только с GitHub проекта, и каждый файл сверяется с проверенным. Свой мод или идею — "
                         "присылай автору."), objectName="dim", wordWrap=True)
        note.setStyleSheet("font-size: 12px;")
        h.addWidget(note, 1)
        self.pane.opts_lay.addWidget(safe)

        self._ready = True
        self.render()

    def showEvent(self, event):
        super().showEvent(event)
        dark = bool(getattr(self.window(), "dark", True))
        self.safe_icon.setPixmap(shield_pixmap(20, QColor("#5fd394") if dark else QColor("#1f9a55")))
        for item, row in self.rows.values():  # тумблер встроенного мода могли переключить в другом месте
            if item["kind"] == "builtin":
                row.set_state(on=bool(item["mod"].enabled()))

    # ---------- данные для списка

    def items(self):
        """Все моды в порядке списка: [(группа, запись)]. Запись — словарь для строки, сцены и кнопок."""
        import icons
        import mods
        en = _lang_en()
        have = mods.installed()
        inside = mods.builtin()
        online = {e["id"]: e for e in (self.online or []) if e["id"] not in inside}
        ids = list(online) + [m for m in have if m not in online]  # тот же порядок, что у ModsPage.render
        out = []
        for mid in ids:
            inst, on = have.get(mid), online.get(mid)
            e = on or inst
            key = f"mod_{mid}"
            if e.get("tile"):
                icons.TILES.setdefault(key, tuple(e["tile"]))
            icons.MOD_LETTERS.setdefault(key, (e["name_en"] if en and e.get("name_en") else e["name"])[:1].upper())
            if inst and inst.get("icon"):
                icons.MOD_ICONS.setdefault(key, os.path.join(mods.STORE, mid, *inst["icon"].split("/")))
            update = bool(inst and on and mods.newer(on["version"], inst["version"]))
            out.append(("inst" if inst else "cat", {
                "kind": "mod", "key": "m:" + mid, "id": mid, "icon": key, "e": e, "inst": inst, "online": on,
                "name": e["name_en"] if en and e.get("name_en") else e["name"],
                "ver": inst["version"] if inst else e["version"], "author": e["author"],
                "author_url": e.get("author_url", ""), "update": update,
                "desc": mod_desc(e, en)}))
        for mod, e in self.builtins:
            key = f"mod_{mod.ID}"
            name = mod.NAME_EN if en else mod.NAME
            icons.TILES.setdefault(key, ("#FF7AD9", "#8B5CFF"))
            icons.MOD_LETTERS.setdefault(key, name[:1].upper())
            out.append(("builtin", {
                "kind": "builtin", "key": "b:" + mod.ID, "id": mod.ID, "icon": key, "mod": mod,
                "name": name, "ver": e["version"] if e else "", "author": mod.AUTHOR,
                "author_url": mod.AUTHOR_URL, "update": False,
                "desc": mod_desc(e, en) if e else (mod.DESCRIPTION_EN if en else mod.DESCRIPTION)}))
        return out

    # ---------- раскладка

    def render(self):
        if not self._ready:  # ModsPage.__init__ зовёт render до того, как собрана новая раскладка
            return
        import icons
        items = self.items()
        clear(self.pane.list_lay)
        self.rows = {}
        groups = (("inst", tr("Установленные")), ("cat", tr("Каталог")), ("builtin", tr("Встроенные моды")))
        for gid, title in groups:
            part = [it for g, it in items if g == gid]
            if gid == "inst" and not part:
                continue
            self.pane.list_lay.addWidget(group_label(title))
            if gid == "cat" and not part:
                empty = QLabel(tr("Пока пусто.") if self.online is not None else tr("Загружаю…"), objectName="dim")
                empty.setStyleSheet("font-size: 13px; padding: 2px 10px 6px 10px;")
                self.pane.list_lay.addWidget(empty)
            for it in part:
                sub = f"{it['ver']} · {it['author']}" if it["ver"] else f"{tr('мод')} · {it['author']}"
                row = ListRow(it["name"], sub, icons.app_icon(it["icon"], 44))
                if it["desc"]:
                    row.setToolTip(it["desc"])
                if it["update"]:
                    row.set_state(trail=tr("Обновление"))
                elif it["kind"] == "mod":
                    row.set_state(on=bool(it["inst"]))
                else:
                    row.set_state(on=bool(it["mod"].enabled()))
                row.clicked.connect(lambda _=False, k=it["key"]: self.select(k))
                self.pane.list_lay.addWidget(row)
                self.rows[it["key"]] = (it, row)
        self.pane.list_lay.addStretch()
        self.render_updates(items)
        keys = [it["key"] for _, it in items]
        if self.sel_key not in keys:  # по умолчанию — первый установленный, иначе первый в списке
            self.sel_key = keys[0] if keys else None
        self.select(self.sel_key)

    def render_updates(self, items):
        """Карточка «Обновления» справа: моды, у которых в каталоге версия новее; кнопка — тот же install."""
        import icons
        import mods
        while self.upd_lay.count() > 1:  # заголовок карточки оставляем
            item = self.upd_lay.takeAt(1)
            if item.widget() is not None:
                item.widget().deleteLater()
        ups = [it for _, it in items if it["update"] and it["online"]["api"] <= mods.API]
        self.upd_card.setVisible(bool(ups))
        for it in ups:
            line = QHBoxLayout()
            line.setSpacing(10)
            ic = QLabel()
            ic.setPixmap(icons.app_icon(it["icon"], 36))
            ic.setFixedSize(36, 36)
            line.addWidget(ic)
            txt = QLabel(f"<b>{_esc(it['name'])}</b><br><span style='font-size:12px; color:"
                         f"{QColor(skins.ACCENT).lighter(140).name()}'>"
                         f"{_esc(tr('Есть обновление: {}').format(it['online']['version']))}</span>")
            line.addWidget(txt, 1)
            box = QWidget()
            box.setLayout(line)
            self.upd_lay.addWidget(box)
            b = self._pill(tr("Обновить до {}").format(it["online"]["version"]), True)
            b.setToolTip(tr("Скачать мод с GitHub Liquid Desktop; каждый файл сверяется с проверенным"))
            b.clicked.connect(lambda _=False, o=it["online"]: self.install(o))
            self.upd_lay.addWidget(b)

    def _pill(self, text, accent=False):
        try:
            return self.PillButton(text, accent=accent)
        except TypeError:  # кнопка без синего варианта
            return self.PillButton(text)

    def select(self, key):
        """Выбрать мод: подсветить строку, сцена, название, плитки и кнопки этого мода."""
        self.sel_key = key
        for k, (it, row) in self.rows.items():
            row.set_state(selected=(k == key))
        it = self.rows.get(key, (None, None))[0]
        self.stage.set_item(it)
        self.show_live(it)
        clear(self.detail)
        if it is None:
            self.head.set("")
            return
        if it["kind"] == "builtin":
            self.show_builtin(it)
        else:
            self.show_mod(it)

    @staticmethod
    def widget_class(it):
        """Класс виджета этого мода, если мод поставлен и он — виджет; иначе None."""
        if it is None or not it.get("id"):
            return None
        import widgets
        return next((c for c in widgets.ALL if c.key == f"mod_{it['id']}"), None)

    def show_live(self, it):
        """Настоящее превью виджета мода вместо нарисованной сцены (если есть из чего)."""
        cls = self.widget_class(it)
        if cls is None or self.live_factory is None:
            if self.live is not None:
                self.live.hide()
            self.stage.show()
            return
        if self.live is None:
            self.live = self.live_factory(cls)
            self.pane.center.insertWidget(0, self.live, 1)
        else:
            self.live.preview.set_cls(cls)
        self.stage.hide()
        self.live.show()
        if self.on_live is not None:
            self.on_live()

    def tiles(self, it, trust_title, trust_sub):
        """Ряд плиток: версия, автор, откуда мод (сверка sha256 / из папки / встроен)."""
        row = QHBoxLayout()
        row.setSpacing(10)
        if it["ver"]:  # у «Желе» своей версии нет (выбор движка — в ряду кнопок)
            row.addWidget(info_tile(_esc(it["ver"]), tr("Версия")))
        author = _esc(it["author"])
        if it["author_url"]:
            author = f"<a href='{_esc(it['author_url'])}' style='color:{skins.ACCENT.name()}'>{author}</a>"
        row.addWidget(info_tile(author, tr("Автор"), rich=True))
        trust = GlassFrame(objectName="tile")
        h = QHBoxLayout(trust)
        h.setContentsMargins(14, 10, 14, 10)
        h.setSpacing(10)
        dark = bool(getattr(self.window(), "dark", True))
        ic = QLabel()
        ic.setPixmap(shield_pixmap(22, QColor("#5fd394") if dark else QColor("#1f9a55")))
        ic.setFixedSize(22, 22)
        h.addWidget(ic)
        v = QVBoxLayout()
        v.setSpacing(0)
        t = QLabel(trust_title)
        t.setStyleSheet("font-size: 14px;")
        v.addWidget(t)
        s = QLabel(trust_sub, objectName="dim", wordWrap=True)
        s.setStyleSheet("font-size: 12px;")
        v.addWidget(s)
        h.addLayout(v, 1)
        row.addWidget(trust, 1)
        self.detail.addLayout(row)

    def notes(self, items):
        for n, bad in items:
            q = QLabel(n, wordWrap=True)
            q.setStyleSheet("font-size: 12px; color: #ff6b6b;" if bad else
                            f"font-size: 12px; color: {skins.ACCENT.name()};")
            self.detail.addWidget(q)

    def switch_box(self, on, connect):
        """Тумблер «Включён / Выключен» справа в ряду кнопок."""
        label = QLabel(tr("Включён") if on else tr("Выключен"), objectName="dim")
        label.setStyleSheet("font-size: 13px;")
        sw = self.Switch()
        sw.set_quiet(on)
        connect(sw)
        sw.toggled.connect(lambda v: label.setText(tr("Включён") if v else tr("Выключен")))
        return label, sw

    def show_mod(self, it):
        """Мод из каталога или поставленный: те же кнопки и обработчики, что в ModRow."""
        import mods
        mid, inst, online, e = it["id"], it["inst"], it["online"], it["e"]
        chip = tr("Есть обновление: {}").format(online["version"]) if it["update"] else \
            tr("Установлен") if inst else tr("Не установлен")
        self.head.set(it["name"], chip, it["desc"])
        if inst and inst.get("source") == "local":
            self.tiles(it, tr("Из папки"), tr("Поставлен из папки — не из каталога Liquid Desktop"))
        else:
            self.tiles(it, tr("Сверка по sha256"), tr("Каждый файл — как в репозитории автора"))
        notes = []
        if e["api"] > mods.API:
            notes.append((tr("Нужна более новая версия Liquid Desktop"), True))
        if mid in mods.errors:
            notes.append((tr("Ошибка: {}").format(mods.errors[mid]), True))
        self.notes(notes)
        side = QHBoxLayout()
        side.setSpacing(10)
        if online and online["api"] <= mods.API and (not inst or inst.get("source") == "local"
                                                      or mods.newer(online["version"], inst["version"])):
            b = self._pill(tr("Обновить") if inst else tr("Установить"), True)
            b.setToolTip(tr("Скачать мод с GitHub Liquid Desktop; каждый файл сверяется с проверенным"))
            b.clicked.connect(lambda: self.install(online))
            side.addWidget(b)
        if inst:
            rm = self._pill(tr("Удалить"))
            rm.setToolTip(tr("Убрать мод с компьютера (его настройки останутся)"))
            rm.clicked.connect(lambda: self.remove(mid))
            side.addWidget(rm)
        side.addStretch()
        if inst:
            def hook(sw):
                sw.setToolTip(tr("Включить мод: его виджет сразу появится в каталоге"))
                sw.toggled.connect(lambda on: self.enable(mid, on))
            label, sw = self.switch_box(mods.is_enabled(mid), hook)
            side.addWidget(label)
            side.addWidget(sw)
        self.detail.addLayout(side)

    def show_builtin(self, it):
        """Встроенный мод: те же контролы, что в BuiltinModRow (выбор версии, если есть, и тумблер)."""
        mod = it["mod"]
        self.head.set(it["name"], tr("Встроен"), it["desc"])
        self.tiles(it, tr("Встроен"), tr("Встроен в Liquid Desktop — включается сразу, без перезапуска"))
        side = QHBoxLayout()
        side.setSpacing(10)
        if self.Segmented is not None and getattr(mod, "VERSIONS", None):  # у мода несколько версий — выбор
            ver = self.Segmented(list(mod.VERSIONS), mod.engine())
            ver.setToolTip(tr(mod.VERSIONS_TIP))
            ver.changed.connect(mod.set_engine)
            side.addWidget(ver)
        side.addStretch()
        row = self.rows.get(it["key"], (None, None))[1]

        def hook(sw):
            sw.setToolTip(tr("Включить или выключить мод"))
            sw.toggled.connect(mod.set_enabled)
            if row is not None:  # точка в списке — сразу
                sw.toggled.connect(lambda on: row.set_state(on=bool(on)))
        label, sw = self.switch_box(bool(mod.enabled()), hook)
        side.addWidget(label)
        side.addWidget(sw)
        self.detail.addLayout(side)
