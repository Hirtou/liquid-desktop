"""Раздел «Погода» в виде «Б» (набросок Weather.dc.html, 08.12.2026): слева поиск места и найденные места,
по центру сцена — погода сейчас (остров и виджет «Погода» на обоях) и подпись места, справа — откуда погода.

Вся логика — из sections.WeatherPage (поиск, выбор места, смена источника, обновление погоды): класс наследует его
и перекладывает готовые контролы в три колонки. Погоду не качает: показывает снимок weather_now.json,
который пишут виджеты и update_snapshot (тот же, что берёт остров)."""
import json
import time

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QFontMetricsF, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QAbstractButton, QHBoxLayout, QLabel, QVBoxLayout, QWidget

import glass
import icons
import skins
from core import config
from lang import tr
from pagekit import (LIST_W, OPTIONS_W, Head, ListRow, Stage, css_color, glass_card, glass_panel, group_label,
                     options_card, scroll_column)
from sections import WeatherPage

NUM_FONT = "Bahnschrift"  # цифры — как в наброске


def font(size, weight=QFont.Normal, family="Segoe UI"):
    f = QFont(family)
    f.setPixelSize(size)
    f.setWeight(weight)
    return f


def text(p, rect, s, size, color, align=Qt.AlignLeft | Qt.AlignVCenter, weight=QFont.Normal, family="Segoe UI"):
    """Строка в прямоугольнике, длинная — с многоточием."""
    f = font(size, weight, family)
    p.setFont(f)
    p.setPen(color)
    p.drawText(rect, align, QFontMetricsF(f).elidedText(s, Qt.ElideRight, rect.width()))


def deg(v):
    """−3° с настоящим минусом, как в наброске."""
    return f"{v}°".replace("-", "−")


def pin_icon(p, r):
    """Значок места: булавка в скруглённом квадрате."""
    p.setPen(Qt.NoPen)
    p.setBrush(QColor(skins.ACCENT))
    p.drawRoundedRect(r, 7, 7)
    c = r.center()
    path = QPainterPath()
    path.moveTo(c.x(), c.y() + 6.5)
    path.cubicTo(c.x() - 7, c.y() - 0.5, c.x() - 5, c.y() - 7.5, c.x(), c.y() - 7.5)
    path.cubicTo(c.x() + 5, c.y() - 7.5, c.x() + 7, c.y() - 0.5, c.x(), c.y() + 6.5)
    p.setPen(QPen(QColor(255, 255, 255), 1.6, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)
    p.drawEllipse(QPointF(c.x(), c.y() - 2.5), 2, 2)


def pin_icon_dim(p, r):
    """Та же булавка, но без заливки акцентом — для мест в списке найденного."""
    p.setPen(Qt.NoPen)
    p.setBrush(QColor(128, 128, 140, 60))
    p.drawRoundedRect(r, 7, 7)
    c = r.center()
    path = QPainterPath()
    path.moveTo(c.x(), c.y() + 6.5)
    path.cubicTo(c.x() - 7, c.y() - 0.5, c.x() - 5, c.y() - 7.5, c.x(), c.y() - 7.5)
    path.cubicTo(c.x() + 5, c.y() - 7.5, c.x() + 7, c.y() - 0.5, c.x(), c.y() + 6.5)
    p.setPen(QPen(QColor(skins.ACCENT).lighter(150), 1.6, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)
    p.drawEllipse(QPointF(c.x(), c.y() - 2.5), 2, 2)


def read_snapshot(W):
    """Снимок погоды для выбранного места — как в WeatherPage.load: свежее 2 часов и того же места. Иначе None."""
    city = config.section("weather").get("city")
    try:
        with open(W.NOW_FILE, encoding="utf-8") as f:
            snap = json.load(f)
        if time.time() - snap.get("updated", 0) < 2 * 3600 and snap.get("city") == city and "temp" in snap:
            return snap
    except (OSError, ValueError, TypeError):
        pass
    return None


class WeatherStage(Stage):
    """Сцена: пилюля погоды острова и виджет «Погода» 2×1 на обоях — по снимку. Нет снимка — так и пишем."""

    def __init__(self):
        super().__init__(352)
        self.snap = None
        self.city = ""

    def set_data(self, snap, city):
        self.snap, self.city = snap, city
        self.update()

    def tag(self, p, center_x, top, s):
        """Подпись на обоях (тёмная плашка)."""
        f = font(11)
        w = QFontMetricsF(f).horizontalAdvance(s) + 18
        r = QRectF(center_x - w / 2, top, w, 20)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(0, 0, 0, 72))
        p.drawRoundedRect(r, 10, 10)
        text(p, r, s, 11, QColor(255, 255, 255, 220), Qt.AlignCenter)

    def paint_content(self, p, rect, dark):
        fg = QColor(glass.CATALOG_THEMES[dark]["fg"])
        dim = QColor(glass.CATALOG_THEMES[dark]["dim"])
        # «На ваших обоях» — слева сверху
        f = font(12)
        w = QFontMetricsF(f).horizontalAdvance(tr("На ваших обоях")) + 20
        r = QRectF(18, 16, w, 24)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(0, 0, 0, 72))
        p.drawRoundedRect(r, 12, 12)
        text(p, r, tr("На ваших обоях"), 12, QColor(255, 255, 255, 220), Qt.AlignCenter)
        snap = self.snap
        cx = rect.center().x()
        if snap is None:
            card = QRectF(cx - 176, rect.center().y() - 70, 352, 140)
            glass_card(p, card, 26, dark)
            text(p, card.adjusted(24, 26, -24, -70), tr("Погоды пока нет"), 20, fg, Qt.AlignCenter, QFont.DemiBold)
            msg = tr("Выбери место слева — погода подтянется сама.") if not self.city else \
                tr("Виджеты ещё не скачали погоду для этого места.")
            f = font(13)
            p.setFont(f)
            p.setPen(dim)
            p.drawText(card.adjusted(24, 70, -24, -18), Qt.AlignHCenter | Qt.AlignTop | Qt.TextWordWrap, msg)
            return
        kind = icons.weather_kind(snap.get("code", 3), snap.get("is_day", 1))
        temp = deg(snap["temp"])
        cond = (snap.get("text") or "").capitalize()
        # пилюля острова: значок, место, описание, температура
        fp = font(13)
        fm = QFontMetricsF(fp)
        ft = font(17, family=NUM_FONT)
        city_w = min(fm.horizontalAdvance(self.city), 150)
        cond_w = min(fm.horizontalAdvance(cond), 130)
        temp_w = QFontMetricsF(ft).horizontalAdvance(temp)
        pw = 8 + 26 + 10 + city_w + 56 + cond_w + 10 + temp_w + 14
        pill = QRectF(cx - pw / 2, 16, pw, 40)
        p.setPen(QPen(QColor(255, 255, 255, 26), 1))
        p.setBrush(QColor(11, 11, 13))
        p.drawRoundedRect(pill, 20, 20)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(54, 198, 255, 46))
        p.drawEllipse(QRectF(pill.left() + 7, pill.top() + 7, 26, 26))
        p.drawPixmap(QRectF(pill.left() + 10, pill.top() + 10, 20, 20), icons.pixmap(kind, 20),
                     QRectF(icons.pixmap(kind, 20).rect()))
        x = pill.left() + 44
        light = QColor(237, 237, 240, 205)
        text(p, QRectF(x, pill.top(), city_w, 40), self.city, 13, light)
        x = pill.right() - 14 - temp_w
        text(p, QRectF(x, pill.top(), temp_w + 2, 40), temp, 17, QColor(237, 237, 240), family=NUM_FONT)
        text(p, QRectF(x - 10 - cond_w, pill.top(), cond_w, 40), cond, 13, light)
        self.tag(p, cx, pill.bottom() + 6, tr("Остров"))
        # виджет «Погода» 2×1
        card = QRectF(cx - 176, 116, 352, 170)
        glass_card(p, card, 26, dark)
        tile = QRectF(card.left() + 16, card.top() + 16, 138, 138)
        path = QPainterPath()
        path.addRoundedRect(tile, 20, 20)
        p.fillPath(path, QColor(91, 107, 134) if snap.get("is_day", 1) else QColor(46, 54, 78))
        pix = icons.pixmap(kind, 96)
        p.drawPixmap(QRectF(tile.center().x() - 48, tile.center().y() - 52, 96, 96), pix, QRectF(pix.rect()))
        if snap.get("hi") is not None and snap.get("lo") is not None:
            band = QRectF(tile.left(), tile.bottom() - 32, tile.width(), 32)
            p.save()
            p.setClipPath(path)
            p.fillRect(band, QColor(15, 18, 28, 90))
            p.restore()
            text(p, band, f"{deg(snap['hi'])}  /  {deg(snap['lo'])}", 13, QColor(255, 255, 255, 230),
                 Qt.AlignCenter, family=NUM_FONT)
        x = tile.right() + 14
        cw = card.right() - 16 - x
        # чип с описанием
        fc = font(11)
        chip_w = min(QFontMetricsF(fc).horizontalAdvance(cond) + 26, cw)
        chip = QRectF(x, card.top() + 16, chip_w, 20)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(54, 198, 255, 40))
        p.drawRoundedRect(chip, 10, 10)
        p.setBrush(QColor(54, 198, 255))
        p.drawEllipse(QPointF(chip.left() + 11, chip.center().y()), 3, 3)
        text(p, chip.adjusted(19, 0, -6, 0), cond, 11, QColor(80, 170, 220) if not dark else QColor(159, 226, 255))
        text(p, QRectF(x, chip.bottom() + 6, cw, 18), self.city, 13, dim)
        text(p, QRectF(x, chip.bottom() + 22, cw, 54), temp, 48, fg, family=NUM_FONT)
        # счётчики внизу: ощущается, ветер, осадки — что есть в снимке
        stats = []
        if snap.get("feels") is not None:
            stats.append((deg(snap["feels"]), tr("ощущ.")))
        if snap.get("wind") is not None:
            stats.append((tr("{} м/с").format(snap["wind"]), tr("ветер")))
        if snap.get("rain") is not None:
            stats.append((f"{snap['rain']}%", tr("осадки")))
        sx = x
        for val, cap in stats:
            vw = max(QFontMetricsF(font(15, family=NUM_FONT)).horizontalAdvance(val),
                     QFontMetricsF(font(11)).horizontalAdvance(cap))
            if sx + vw > card.right() - 12:
                break
            text(p, QRectF(sx, card.bottom() - 52, vw + 2, 20), val, 15, fg, family=NUM_FONT)
            text(p, QRectF(sx, card.bottom() - 32, vw + 2, 16), cap, 11, dim)
            sx += vw + 14
        self.tag(p, cx, card.bottom() + 8, tr("Виджет «Погода», 2×1"))


class NowCard(QWidget):
    """Погода сейчас крупно: значок, температура, описание и плитки (ощущается, ветер, днём/ночью, осадки)."""

    def __init__(self):
        super().__init__()
        self.snap = None
        self.setFixedHeight(120)

    def set_data(self, snap):
        self.snap = snap
        self.setVisible(snap is not None)
        self.update()

    def paintEvent(self, event):
        if self.snap is None:
            return
        dark = bool(getattr(self.window(), "dark", True))
        th = glass.CATALOG_THEMES[dark]
        fg, dim = QColor(th["fg"]), QColor(th["dim"])
        snap = self.snap
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.setPen(QPen(css_color(th["cardline"]), 1))
        p.setBrush(css_color(th["card"]))
        p.drawRoundedRect(r, 22, 22)
        # значок
        box = QRectF(20, (self.height() - 84) / 2, 84, 84)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(54, 198, 255, 36))
        p.drawRoundedRect(box, 22, 22)
        kind = icons.weather_kind(snap.get("code", 3), snap.get("is_day", 1))
        pix = icons.pixmap(kind, 58)
        p.drawPixmap(QRectF(box.center().x() - 29, box.center().y() - 29, 58, 58), pix, QRectF(pix.rect()))
        # плитки справа
        tiles = []
        if snap.get("feels") is not None:
            tiles.append((deg(snap["feels"]), tr("Ощущается")))
        if snap.get("wind") is not None:
            tiles.append((tr("{} м/с").format(snap["wind"]), tr("Ветер")))
        if snap.get("hi") is not None and snap.get("lo") is not None:
            tiles.append((f"{deg(snap['hi'])} / {deg(snap['lo'])}", tr("Днём / ночью")))
        if snap.get("rain") is not None:
            tiles.append((f"{snap['rain']}%", tr("Осадки")))
        tw, gap = 112, 10
        n = len(tiles)
        # сколько плиток влезает рядом с температурой (не меньше 230 px под неё)
        while n and self.width() - 20 - n * tw - (n - 1) * gap < box.right() + 20 + 210:
            n -= 1
        x = self.width() - 20 - n * tw - max(0, n - 1) * gap
        right_edge = x - 16 if n else self.width() - 20
        for val, cap in tiles[:n]:
            t = QRectF(x, (self.height() - 84) / 2, tw, 84)
            p.setPen(QPen(css_color(th["cardline"]), 1))
            p.setBrush(css_color(th["card"]))
            p.drawRoundedRect(t, 18, 18)
            text(p, QRectF(t.left() + 14, t.top() + 12, tw - 20, 32), val, 22, fg, family=NUM_FONT)
            text(p, QRectF(t.left() + 14, t.top() + 48, tw - 20, 22), cap, 12, dim)
            x += tw + gap
        # температура и описание
        tx = box.right() + 20
        text(p, QRectF(tx, box.top() - 8, right_edge - tx, 70), deg(snap["temp"]), 60, fg, family=NUM_FONT)
        text(p, QRectF(tx, box.top() + 62, right_edge - tx, 22), (snap.get("text") or "").capitalize(), 15, dim)
        p.end()


class SourceCard(QAbstractButton):
    """Карточка источника погоды «один из»: значок, название, подпись, справа — кружок с галочкой.
    Заменяет тумблер старого раздела: те же set_quiet / setEnabled, что зовёт WeatherPage.load."""

    def __init__(self, name, title):
        super().__init__(cursor=Qt.PointingHandCursor)
        self.name, self.title = name, title
        self.sub = ""
        self.on = False
        self.setAttribute(Qt.WA_Hover)
        self.setFixedHeight(64)
        self.setToolTip(tr("Брать погоду из этого источника"))

    def set_quiet(self, on):
        if on != self.on:
            self.on = on
            self.update()

    def set_sub(self, sub):
        if sub != self.sub:
            self.sub = sub
            self.update()

    def glyph(self, p, r, color):
        """Значок источника: станция (Open-Meteo + станция), шар (модель, MET Norway), ключ (сайты с ключом)."""
        p.setPen(QPen(color, 1.7, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        p.setBrush(Qt.NoBrush)
        c = r.center()
        if self.name == "auto":
            p.drawLine(QPointF(c.x(), c.y() - 1), QPointF(c.x(), c.y() + 8))
            p.drawLine(QPointF(c.x() - 4, c.y() + 8), QPointF(c.x() + 4, c.y() + 8))
            p.drawEllipse(QPointF(c.x(), c.y() - 3), 2, 2)
            for s in (-1, 1):
                arc = QRectF(c.x() - 7, c.y() - 10, 14, 14)
                p.drawArc(arc, (0 if s > 0 else 180) * 16 - 50 * 16 * s, 100 * 16 * s)
        elif self.name in ("yandex", "owm"):
            p.drawEllipse(QPointF(c.x() - 3.5, c.y() - 3.5), 4, 4)
            p.drawLine(QPointF(c.x() - 0.6, c.y() - 0.6), QPointF(c.x() + 7, c.y() + 7))
            p.drawLine(QPointF(c.x() + 4, c.y() + 4), QPointF(c.x() + 6.5, c.y() + 1.5))
        else:
            p.drawEllipse(c, 8, 8)
            p.drawLine(QPointF(c.x() - 8, c.y()), QPointF(c.x() + 8, c.y()))
            p.drawEllipse(c, 3.5, 8)

    def paintEvent(self, event):
        dark = bool(getattr(self.window(), "dark", True))
        th = glass.CATALOG_THEMES[dark]
        acc = QColor(skins.ACCENT)
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        if not self.isEnabled():
            p.setOpacity(0.45)
        r = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        if self.on:
            fill = QColor(acc)
            fill.setAlpha(46 if dark else 36)
            p.setPen(QPen(acc, 2))
            p.setBrush(fill)
        else:
            p.setPen(QPen(css_color(th["cardline"]), 1))
            p.setBrush(css_color(th["cardhover"] if self.underMouse() and self.isEnabled() else th["card"]))
        p.drawRoundedRect(r, 18, 18)
        box = QRectF(12, (self.height() - 38) / 2, 38, 38)
        p.setPen(Qt.NoPen)
        p.setBrush(acc if self.on else QColor(128, 128, 140, 50))
        p.drawRoundedRect(box, 12, 12)
        self.glyph(p, box, QColor(255, 255, 255) if self.on else (acc.lighter(160) if dark else acc))
        x = box.right() + 12
        w = self.width() - x - 40
        text(p, QRectF(x, 11, w, 22), self.title, 14, QColor(th["fg"]), weight=QFont.DemiBold)
        text(p, QRectF(x, 33, w, 18), self.sub, 12, QColor(th["dim"]))
        mark = QPointF(self.width() - 24, self.height() / 2)
        if self.on:
            p.setPen(Qt.NoPen)
            p.setBrush(acc)
            p.drawEllipse(mark, 10, 10)
            p.setPen(QPen(QColor(255, 255, 255), 2.2, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            path = QPainterPath()
            path.moveTo(mark.x() - 4.5, mark.y())
            path.lineTo(mark.x() - 1, mark.y() + 3.5)
            path.lineTo(mark.x() + 4.5, mark.y() - 3)
            p.setBrush(Qt.NoBrush)
            p.drawPath(path)
        else:
            p.setPen(QPen(QColor(th["dim"]), 1.6))
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(mark, 8, 8)
        p.end()


class WeatherPane(WeatherPage):
    """«Погода» в три колонки: место слева, погода сейчас по центру, источник справа."""

    def __init__(self, Switch, Segmented, PillButton):
        super().__init__(Switch, Segmented, PillButton)
        W = self.W
        # готовые контролы старого раздела: поле, «Найти», строка состояния; старые карточки — убрать
        find = self.findChildren(PillButton)[0]
        keep = (self.query, find, self.status, self.now)
        for w in keep:
            w.setParent(None)
        QWidget().setLayout(self.layout())  # старые карточки (и тумблеры источников) уходят вместе с ней
        self.now.hide()  # строку «Сейчас» WeatherPage.load всё ещё пишет — показывает сцена
        self.now.setParent(self)

        body = QHBoxLayout(self)
        body.setContentsMargins(0, 0, 0, 0)
        body.setSpacing(14)

        # слева — поиск места и найденные места
        list_area, left = scroll_column(LIST_W)
        left.setSpacing(8)
        cap = QLabel(tr("Город или село"), objectName="dim")
        cap.setStyleSheet("font-size: 12px; padding: 0 4px;")
        left.addWidget(cap)
        row = QHBoxLayout()
        row.setSpacing(6)
        self.query.setMinimumWidth(0)
        self.query.setMaximumWidth(16777215)
        self.query.setFixedHeight(36)
        find.setFixedHeight(36)
        row.addWidget(self.query, 1)
        row.addWidget(find)
        left.addLayout(row)
        self.status.setWordWrap(True)
        self.status.setStyleSheet("font-size: 12px; padding: 0 4px;")
        left.addWidget(self.status)
        self.found_head = group_label(tr("Найдено"))
        left.addWidget(self.found_head)
        self.results = QVBoxLayout()  # сюда WeatherPage.show_found / clear_results кладут места
        self.results.setSpacing(2)
        left.addLayout(self.results)
        left.addWidget(group_label(tr("Выбрано")))
        self.place_row = ListRow("", None, pin_icon)
        self.place_row.set_state(selected=True)
        self.place_row.setCursor(Qt.ArrowCursor)
        left.addWidget(self.place_row)
        left.addStretch()
        note = QLabel(tr("Для виджетов «Погода», «Метеочасы», «Солнце» и пилюли погоды в острове."),
                      objectName="dim", wordWrap=True)
        note.setStyleSheet("font-size: 12px; padding: 4px 6px;")
        left.addWidget(note)
        # колонки — в общих стеклянных панелях, как на других вкладках (без них «Погода» лежала прямо на фоне)
        left_panel, lp = glass_panel((8, 10, 4, 10))
        lp.addWidget(list_area)
        body.addWidget(left_panel)

        # по центру — сцена, подпись места, погода сейчас
        center = QVBoxLayout()
        center.setSpacing(12)
        self.stage = WeatherStage()
        center.addWidget(self.stage)
        self.head = Head()
        center.addWidget(self.head)
        self.now_card = NowCard()
        center.addWidget(self.now_card)
        center.addStretch()
        center_panel, cp = glass_panel((18, 16, 18, 16))
        cp.addLayout(center)
        body.addWidget(center_panel, 1)

        # справа — откуда погода
        opts_area, right = scroll_column(OPTIONS_W)
        card, lay = options_card(tr("Откуда погода"), tr("Сайты с ключом (Яндекс, OpenWeatherMap) — ключ "
                                                         "вписывается в меню виджета «Погода» (правый клик)."))
        lay.setSpacing(8)
        self.sources = {}  # те же имена, что у тумблеров: WeatherPage.load их отмечает и гасит
        for name, label in W.SOURCES.items():
            c = SourceCard(name, label)
            c.clicked.connect(lambda _=False, n=name: self.set_source(n))
            lay.addWidget(c)
            self.sources[name] = c
        right.addWidget(card)
        right.addStretch()
        body.addWidget(opts_area)
        self.show_found([])
        self.status.setText("")

    def load(self):
        super().load()
        W = self.W
        cfg = config.section("weather")
        city = cfg.get("city") or ""
        snap = read_snapshot(W)
        self.stage.set_data(snap, city)
        self.now_card.set_data(snap)
        source = W.current_source(cfg)
        for name, c in self.sources.items():
            if name not in W.KEYS:
                c.set_sub(tr("без ключа"))
            elif W.valid_key(cfg.get(W.KEYS[name])):
                c.set_sub(tr("свой ключ вписан"))
            else:
                c.set_sub(tr("нужен свой ключ"))
        if snap is not None:
            mins = int((time.time() - snap.get("updated", 0)) // 60)
            when = tr("обновлено только что") if mins < 1 else tr("обновлено {} мин назад").format(mins)
            self.head.set(city, tr("Сейчас"), f"{W.SOURCES.get(source, '')}  ·  {when}")
        else:
            self.head.set(city or tr("не выбрано"), None, W.SOURCES.get(source, ""))
        self.place_row.title = city or tr("не выбрано")
        self.place_row.set_state(trail=deg(snap["temp"]) if snap else "")
        self.place_row.update()

    def show_found(self, places):
        """Как в WeatherPage, только места — строками списка (название и область)."""
        self.clear_results()
        has = isinstance(places, list) and bool(places)
        self.found_head.setVisible(has)
        if isinstance(places, str):
            self.status.setText(places)
            return
        if not places:
            if self.status.text() == tr("ищу…"):
                self.status.setText(tr("город не найден"))
            return
        self.status.setText(tr("Выбери своё:"))
        for p in places[:6]:
            b = ListRow(p["city"], p.get("region") or None, pin_icon_dim)
            b.setToolTip(", ".join(x for x in (p["city"], p.get("region", "")) if x))
            b.clicked.connect(lambda _=False, p=p: self.choose(p))
            self.results.addWidget(b)

    def choose(self, place):
        super().choose(place)
        self.found_head.hide()
