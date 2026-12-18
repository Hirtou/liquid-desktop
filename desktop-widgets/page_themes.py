"""Раздел «Темы» в виде «Б» (08.12.2026): слева список тем, по центру сцена — виджеты и капсула острова
в выбранной в списке теме, справа размер свечения и своя тема.

Нажатие на тему в списке сразу включает её у всех виджетов и острова (тот же set_skin, что у карточек
раньше): «только показать» пользователь принял за «не работает» — «поставил ёлку, но не меняется»
(08.12.2026). Редактор своей темы широкий — открывается кнопкой «Открыть редактор» на место сцены
и колонки настроек, «Готово» возвращает сцену."""
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QConicalGradient, QFont, QLinearGradient, QPainter, QPainterPath, QPen, QPixmap
from PySide6.QtWidgets import QHBoxLayout, QLabel, QVBoxLayout, QWidget

import applog
import core
import pagekit
import sections
import skins
import theme_editor
from core import config, set_custom, set_glow_size
from lang import tr


def paint_glass(p, box, radius, sid, small=False, glow_size=50, light=False):
    """Стекло темы sid (не обязательно текущей) на прямоугольнике box: свечение, заливка, объём, кромка,
    у «Ёлки» — гирлянда. Как у карточек тем раньше (sections.ThemeCard). small — значок в списке: без
    ореола-картинки. light — светлое стекло (выбрана «Светлая» в «Стекле виджетов»). -> (акцент, акцент2)."""
    tint, k, rim, glow, acc, acc2, dark = skins.preview(sid)
    if light:
        dark = False
        lt = skins.SKINS[sid].get("light_tint")
        if lt:
            tint, k = QColor(lt[0]), lt[1]
    s = skins.SKINS[sid]
    path = QPainterPath()
    path.addRoundedRect(box, radius, radius)
    custom = sid == "custom"
    spec = skins._custom or skins.custom_spec()
    glowing = False
    if custom:
        lay = theme_editor._spec_glow(spec)
        glowing = lay is not None
        top = bottom = None
        scale = skins.glow_scale(spec)
    elif glow is not None:
        lay, (top, bottom) = None, glow
        glowing = True
        scale = skins.glow_scale({"glow_size": glow_size})
    if glowing and not small:  # ореол той же функцией, что у настоящих виджетов
        M = 16
        shape = QPainterPath()
        shape.addRoundedRect(QRectF(0, 0, box.width(), box.height()), radius, radius)
        img = skins.glow_image(shape, box.width(), box.height(), M, top, bottom, strength=0.8, spread=6,
                               res=p.device().devicePixelRatioF(), layout=lay, scale=scale)
        p.drawImage(QRectF(box.left() - M, box.top() - M, box.width() + 2 * M, box.height() + 2 * M), img)
    elif glowing and glow is not None:  # значок «Неона»: пара колец ореола
        p.setBrush(Qt.NoBrush)
        for i in range(2):
            d = 1 + i * 1.2
            r = box.adjusted(-d, -d, d, d)
            p.setPen(skins.glow_pen(r, glow[0], glow[1], 150 * (1 - i / 2) ** 1.6, 1.4))
            p.drawRoundedRect(r, radius + d, radius + d)
    p.fillPath(path, QColor(18, 19, 26, 200) if dark else
               QColor(236, 238, 244, 190) if light else QColor(40, 44, 54, 150))
    if tint is not None:
        if isinstance(tint, tuple):
            g = QLinearGradient(box.topLeft(), box.bottomRight())
            c1, c2 = QColor(tint[0]), QColor(tint[1])
            c1.setAlphaF(k)
            c2.setAlphaF(k)
            g.setColorAt(0, c1)
            g.setColorAt(1, c2)
            p.fillPath(path, g)
        else:
            c = QColor(tint)
            c.setAlphaF(min(1.0, k + 0.1))
            p.fillPath(path, c)
    if custom:
        p.fillPath(path, skins.qt_gradient(spec["fill"], box, skins.FILL_MAX))
    if not small:
        skins.bevel(p, path, box, dark, min(0.8, 0.7 * box.height() / 102))
    if custom:
        rg = skins.qt_gradient(spec["rim"], box)
    else:
        rg = QLinearGradient(box.topLeft(), box.bottomLeft())
        for at, c in ((0, rim[0]), (1, rim[1])):
            c = QColor(c)
            c.setAlpha(240 if glow is not None else 150 if c.alpha() == 255 else c.alpha())
            rg.setColorAt(at, c)
    p.setPen(QPen(rg, (1.8 if glowing else 1.0) if not small else 1.2))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)
    if s.get("lights"):  # гирлянда «Ёлки» — неподвижная
        if small:
            skins.paint_lights(p, box, radius, 0, spacing=7.0, size=0.35, palette=s.get("lights"))
        else:
            skins.paint_lights(p, box, radius, 0, spacing=22.0, size=0.8, palette=s.get("lights"))
    return QColor(acc), QColor(acc2)


def light_glass():
    """Виджеты сейчас в светлом стекле: «Светлая» в «Стекле виджетов» — сцена темы тоже светлая."""
    return config.section("app").get("theme") == "light"


def swatch_icon(sid):
    """Значок строки списка: кусочек обоев и на нём квадратик стекла темы."""
    def paint(p, r):
        p.setRenderHint(QPainter.Antialiasing)
        g = QLinearGradient(r.topLeft(), r.bottomRight())
        for at, c in ((0, "#5a4bd0"), (0.55, "#2a8fbf"), (1, "#d0704a")):
            g.setColorAt(at, QColor(c))
        p.setPen(Qt.NoPen)
        p.setBrush(g)
        p.drawRoundedRect(r, 7, 7)
        paint_glass(p, r.adjusted(4, 4, -4, -4), 4.5, sid, small=True)
    return paint


def _font(family, px):
    f = QFont(family)
    f.setPixelSize(max(1, int(px)))
    return f


class ThemeStage(pagekit.Stage):
    """Сцена: капсула острова и три виджета (часы, вода, плеер) в стекле выбранной темы.
    Рисуется один раз в картинку; заново — при смене темы, размера, своей темы или размера свечения."""

    def __init__(self):
        super().__init__(min_h=400)
        self.sid = skins.current_id()
        self._key, self._pix = None, None

    def set_skin(self, sid):
        self.sid = sid
        self.update()

    def paint_content(self, p, rect, dark):
        dpr = self.devicePixelRatioF()
        gs = skins.glow_size_of(config.section("app"), self.sid)
        key = (self.sid, self.size().toTuple(), dpr, skins.version, gs, light_glass(),
               repr(skins._custom) if self.sid == "custom" else None)
        if key != self._key:
            self._key = key
            pix = QPixmap(max(1, int(self.width() * dpr)), max(1, int(self.height() * dpr)))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            q = QPainter(pix)
            q.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
            self._draw(q, rect, gs)
            q.end()
            self._pix = pix
        p.drawPixmap(0, 0, self._pix)

    def _draw(self, p, rect, gs):
        # раскладка наброска (в точках при масштабе 1): капсула 300×44, под ней блок 440 шириной:
        # часы 280×136 + вода 136×136, ниже плеер 280×136 со сдвигом вправо
        bw, bh = 440, 44 + 44 + 136 * 2 + 20
        s = min(1.25, (rect.width() - 60) / bw, (rect.height() - 50) / bh)
        x0 = rect.center().x() - bw * s / 2
        y0 = rect.center().y() - bh * s / 2
        light = light_glass()
        fg = QColor(21, 21, 23) if light else QColor(245, 246, 251)
        dim = QColor(21, 21, 23, 150) if light else QColor(245, 246, 251, 185)
        track = QColor(20, 24, 40, 30) if light else QColor(255, 255, 255, 40)
        # капсула острова
        isl = QRectF(rect.center().x() - 150 * s, y0, 300 * s, 44 * s)
        acc, acc2 = paint_glass(p, isl, isl.height() / 2, self.sid, glow_size=gs, light=light)
        art = QRectF(isl.left() + 7 * s, isl.top() + 7 * s, 30 * s, 30 * s)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#b3263a"))
        p.drawRoundedRect(art, 9 * s, 9 * s)
        p.setPen(fg)
        p.setFont(_font("Segoe UI Semibold", 13 * s))
        p.drawText(QRectF(art.right() + 10 * s, isl.top() + 5 * s, 180 * s, 18 * s),
                   Qt.AlignLeft | Qt.AlignVCenter, "Blinding Lights")
        p.setPen(dim)
        p.setFont(_font("Segoe UI", 11 * s))
        p.drawText(QRectF(art.right() + 10 * s, isl.top() + 22 * s, 180 * s, 16 * s),
                   Qt.AlignLeft | Qt.AlignVCenter, "The Weeknd")
        p.setPen(Qt.NoPen)
        p.setBrush(acc2)
        for i, h in enumerate((10, 18, 13, 7)):  # эквалайзер
            bx = isl.right() - (16 + (3 - i) * 6) * s
            p.drawRoundedRect(QRectF(bx, isl.center().y() - h * s / 2, 3 * s, h * s), 1.5 * s, 1.5 * s)
        # часы 2×1
        top = y0 + 88 * s
        clock = QRectF(x0, top, 280 * s, 136 * s)
        paint_glass(p, clock, 26 * s, self.sid, glow_size=gs, light=light)
        p.setPen(fg)
        p.setFont(_font("Bahnschrift", 56 * s))
        p.drawText(QRectF(clock.left() + 22 * s, clock.top() + 22 * s, 240 * s, 64 * s),
                   Qt.AlignLeft | Qt.AlignVCenter, "14:27")
        p.setPen(dim)
        p.setFont(_font("Segoe UI", 14 * s))
        p.drawText(QRectF(clock.left() + 24 * s, clock.top() + 88 * s, 240 * s, 22 * s),
                   Qt.AlignLeft | Qt.AlignVCenter, tr("понедельник"))
        # вода 1×1: кольцо акцента
        water = QRectF(x0 + 300 * s, top, 136 * s, 136 * s)
        paint_glass(p, water, 26 * s, self.sid, glow_size=gs, light=light)
        c = water.center()
        R = 38 * s
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(track, 8 * s, Qt.SolidLine, Qt.RoundCap))
        p.drawEllipse(c, R, R)
        ring = QConicalGradient(c, 90)
        ring.setColorAt(0, acc2)
        ring.setColorAt(1, acc)
        p.setPen(QPen(ring, 8 * s, Qt.SolidLine, Qt.RoundCap))
        p.drawArc(QRectF(c.x() - R, c.y() - R, 2 * R, 2 * R), 90 * 16, -225 * 16)
        p.setPen(fg)
        p.setFont(_font("Bahnschrift", 24 * s))
        p.drawText(QRectF(c.x() - R, c.y() - 18 * s, 2 * R, 26 * s), Qt.AlignCenter, "5/8")
        p.setPen(dim)
        p.setFont(_font("Segoe UI", 11 * s))
        p.drawText(QRectF(c.x() - R, c.y() + 8 * s, 2 * R, 16 * s), Qt.AlignCenter, tr("стаканов"))
        # плеер 2×1
        pl = QRectF(x0 + 160 * s, top + 156 * s, 280 * s, 136 * s)
        paint_glass(p, pl, 26 * s, self.sid, glow_size=gs, light=light)
        cover = QRectF(pl.left() + 16 * s, pl.top() + 17 * s, 102 * s, 102 * s)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#b3263a"))
        p.drawRoundedRect(cover, 16 * s, 16 * s)
        p.setPen(QPen(QColor(255, 214, 120, 230), 2 * s))
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(cover.center().x(), cover.top() + 45 * s), 29 * s, 29 * s)
        tx = cover.right() + 14 * s
        tw = pl.right() - 16 * s - tx
        p.setPen(fg)
        p.setFont(_font("Segoe UI Semibold", 15 * s))
        p.drawText(QRectF(tx, pl.top() + 16 * s, tw, 22 * s), Qt.AlignLeft | Qt.AlignVCenter, "Blinding Lights")
        p.setPen(dim)
        p.setFont(_font("Segoe UI", 12 * s))
        p.drawText(QRectF(tx, pl.top() + 38 * s, tw, 18 * s), Qt.AlignLeft | Qt.AlignVCenter, "The Weeknd")
        bar = QRectF(tx, pl.bottom() - 38 * s, tw, 4 * s)
        p.setPen(Qt.NoPen)
        p.setBrush(track)
        p.drawRoundedRect(bar, 2 * s, 2 * s)
        g = QLinearGradient(bar.topLeft(), bar.topRight())
        g.setColorAt(0, acc)
        g.setColorAt(1, acc2)
        p.setBrush(g)
        p.drawRoundedRect(QRectF(bar.left(), bar.top(), bar.width() * 0.51, bar.height()), 2 * s, 2 * s)
        p.setPen(dim)
        p.setFont(_font("Bahnschrift", 11 * s))
        times = QRectF(tx, bar.bottom() + 5 * s, tw, 16 * s)
        p.drawText(times, Qt.AlignLeft | Qt.AlignVCenter, "1:42")
        p.drawText(times, Qt.AlignRight | Qt.AlignVCenter, "3:20")


class CustomMini(QWidget):
    """Мини-виджет своей темы в карточке справа (те же цвета, что в редакторе)."""

    def __init__(self, editor):
        super().__init__()
        self.editor = editor
        self.setFixedHeight(104)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        h = 80
        w = min(self.width() - 24, 250)
        box = QRectF((self.width() - w) / 2, (self.height() - h) / 2, w, h)
        theme_editor.draw_mini(p, box, self.editor.spec, glow_res=self.devicePixelRatioF())
        p.end()


class ThemesPane(sections.ThemesPage):
    """Темы: список — сцена — настройки. Контролы (ползунок свечения, редактор своей темы) создаёт старый
    ThemesPage, здесь они только переложены."""

    def __init__(self, Segmented, PillButton, Switch=None):
        super().__init__(Segmented, PillButton)
        # старую раскладку разобрать: сетку карточек — убрать, ползунок свечения и редактор — забрать
        old = self.layout()
        old_card = old.itemAt(0).widget()
        old.removeWidget(self.editor)
        old.removeWidget(old_card)
        for w in (self.glow_size, self.glow_size_val):
            w.setParent(None)
        old_card.deleteLater()
        self.cards = []
        QWidget().setLayout(old)

        self.sel = skins.current_id()  # тема, показанная на сцене (не обязательно включённая)
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        self.pane = pagekit.ThreePane()
        root.addWidget(self.pane)

        # слева — все темы
        self.pane.list_lay.addWidget(pagekit.group_label(tr("Темы оформления")))
        self.rows = {}
        for sid in skins.ORDER:
            s = skins.SKINS[sid]
            row = pagekit.ListRow(s["name"], s["sub"], icon=swatch_icon(sid))
            row.setToolTip(f"{s['name']} — {s['sub']}")
            row.clicked.connect(lambda _=False, k=sid: self.pick(k))
            self.pane.list_lay.addWidget(row)
            self.rows[sid] = row
        self.pane.list_lay.addStretch()

        # по центру — сцена и подпись с кнопкой
        self.view = QWidget()
        v = QVBoxLayout(self.view)
        v.setContentsMargins(0, 0, 0, 0)
        v.setSpacing(14)
        self.stage = ThemeStage()
        v.addWidget(self.stage, 1)
        h = QHBoxLayout()
        h.setSpacing(16)
        self.head = pagekit.Head()
        h.addWidget(self.head, 1)
        self.apply_btn = self._apply_button(PillButton, lambda: self.choose(self.sel))
        h.addWidget(self.apply_btn, 0, Qt.AlignVCenter)
        v.addLayout(h)
        self.pane.center.addWidget(self.view)

        # по центру же — редактор своей темы (на всю ширину сцены и настроек)
        self.edit_view = QWidget()
        e = QVBoxLayout(self.edit_view)
        e.setContentsMargins(0, 0, 0, 0)
        e.setSpacing(10)
        bar = QHBoxLayout()
        bar.setSpacing(10)
        done = PillButton(tr("Готово"))
        done.setFixedHeight(36)
        done.clicked.connect(self.close_editor)
        bar.addWidget(done)
        bar.addStretch()
        self.apply_custom = self._apply_button(PillButton, lambda: self.choose("custom"))
        bar.addWidget(self.apply_custom)
        e.addLayout(bar)
        area, col = pagekit.scroll_column()
        col.addWidget(self.editor)
        col.addStretch()
        e.addWidget(area, 1)
        self.edit_view.hide()
        self.pane.center.addWidget(self.edit_view)
        self.editor.show()

        # справа — что делает тема, размер свечения, своя тема
        card, lay = pagekit.options_card(
            tr("Тема оформления"), tr("Меняет стекло, кромку и цвет кнопок сразу у всех виджетов и у острова. "
                                      "Liquid — как было до тем; «Авто» берёт цвет из обоев."))
        self.pane.opts_lay.addWidget(card)
        self.glow_row, lay = pagekit.options_card(tr("Размер свечения"))
        sr = QHBoxLayout()
        sr.setSpacing(10)
        self.glow_size.setMinimumWidth(0)
        self.glow_size.setMaximumWidth(16777215)
        sr.addWidget(self.glow_size, 1)
        self.glow_size_val.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        sr.addWidget(self.glow_size_val)
        lay.addLayout(sr)
        self.glow_note = QLabel(objectName="dim", wordWrap=True)
        self.glow_note.setStyleSheet("font-size: 12px;")
        lay.addWidget(self.glow_note)
        self.pane.opts_lay.addWidget(self.glow_row)
        # снег на рабочем столе и сугробы на виджетах — с любой темой
        self.snow_card, lay = pagekit.options_card(tr("Снег"))
        self.snow = Switch() if Switch else None
        if self.snow is not None:
            self.snow.set_quiet(core.snow_on())
            self.snow.toggled.connect(self._snow)
            lay.addWidget(pagekit.option_row(tr("Снег на рабочем столе"), self.snow,
                                             tr("С любой темой. Падает над обоями (рисует видеокарта), на виджетах "
                                                "наметает сугробы — потащи виджет, и снег осыплется. В игре и под "
                                                "развёрнутым окном стоит")))
        self.pane.opts_lay.addWidget(self.snow_card)
        card, lay = pagekit.options_card(tr("Кастомная тема"), skins.SKINS["custom"]["sub"])
        self.mini = CustomMini(self.editor)
        lay.addWidget(self.mini)
        open_btn = PillButton(tr("Открыть редактор"))
        open_btn.setFixedHeight(36)
        open_btn.clicked.connect(self.open_editor)
        lay.addWidget(open_btn)
        self.pane.opts_lay.addWidget(card)
        self.pane.opts_lay.addStretch()
        self.show_skin(self.sel)

    @staticmethod
    def _apply_button(PillButton, slot):
        """Кнопка «Применить ко всем»; у уже включённой темы — серая «Применена»."""
        b = PillButton(tr("Применить ко всем"), accent=True)
        b.setFixedHeight(44)
        fm = b.fontMetrics()
        b.setMinimumWidth(max(fm.horizontalAdvance(tr("Применить ко всем")),
                              fm.horizontalAdvance(tr("Применена"))) + 48)
        b.clicked.connect(slot)
        return b

    # ── выбор и применение ─────────────────────────────────────────────────────────────────────
    def pick(self, sid):
        """Выбрать тему: показать на сцене и сразу включить везде."""
        if self.edit_view.isVisible() and sid != "custom":
            self.close_editor()
        self.sel = sid
        self.stage.set_skin(sid)
        self.choose(sid)

    def show_skin(self, sid):
        """Показать тему на сцене, не включая её (при открытии раздела и в редакторе своей темы)."""
        self.sel = sid
        self.stage.set_skin(sid)
        self.refresh()

    def choose(self, sid):
        """Включить тему у всех виджетов и острова (как карточкой раньше)."""
        if sid != skins.current_id():
            sections.set_skin(sid)
        self.stage.update()
        self.refresh()

    def refresh(self):
        cur = skins.current_id()
        for sid, row in self.rows.items():
            row.set_state(selected=sid == self.sel, trail=tr("Сейчас") if sid == cur else "")
            row.update()  # значок своей темы мог поменяться
        s = skins.SKINS[self.sel]
        self.head.set(s["name"], tr("Со свечением") if skins.has_glow(self.sel) else None,
                      tr("Сейчас: {}").format(skins.SKINS[cur]["name"]))
        for b, sid in ((self.apply_btn, self.sel), (self.apply_custom, "custom")):
            on = sid == cur
            b.setText(tr("Применена") if on else tr("Применить ко всем"))
            b.setEnabled(not on)
            b.update()
        self.sync_glow()

    def sync_glow(self):
        """Ползунок свечения — у встроенной темы со свечением, значение именно выбранной в списке темы."""
        if not hasattr(self, "glow_note"):  # зовёт и конструктор старого класса — до новой раскладки
            return
        sid = self.sel
        builtin = sid != "custom" and skins.has_glow(sid)
        self.glow_size.setVisible(builtin)
        self.glow_size_val.setVisible(builtin)
        if builtin:
            v = skins.glow_size_of(config.section("app"), sid)
            self.glow_size.blockSignals(True)
            self.glow_size.setValue(v)
            self.glow_size.blockSignals(False)
            self.glow_size_val.setText(f"{v}%")
            self.glow_note.setText(tr("Меньше — тонкий ореол у самой кромки, больше — широкое яркое свечение"))
        elif sid == "custom":
            self.glow_note.setText(tr("У своей темы — в редакторе"))
        else:
            names = [skins.SKINS[k]["name"] for k in skins.ORDER if k != "custom" and skins.SKINS[k]["glow"]]
            self.glow_note.setText(tr("Есть у тем: {}").format(", ".join(names + [skins.SKINS["custom"]["name"]])))

    def _snow(self, on):
        config.section("app")["snow"] = bool(on)
        config.save()
        core.redraw_skin()
        try:
            import snow
            snow.refresh()
        except Exception as e:
            applog.error("snow.refresh", e)

    def _glow_size(self, v):
        self.glow_size_val.setText(f"{v}%")
        set_glow_size(self.sel, v)
        self.stage.update()

    def set_custom(self, spec):
        set_custom(spec)
        self.mini.update()
        self.stage.update()
        self.rows["custom"].update()
        if self.sel == "custom":
            self.refresh()  # «Со свечением» включили или выключили

    # ── редактор своей темы ─────────────────────────────────────────────────────────────────────
    def open_editor(self):
        self.show_skin("custom")  # редактор только показывает свою тему; включает её «Применить ко всем»
        self.view.hide()
        self.pane.opts_area.hide()
        self.edit_view.show()

    def close_editor(self):
        self.edit_view.hide()
        self.view.show()
        self.pane.opts_area.show()

    def showEvent(self, event):
        QWidget.showEvent(self, event)
        self.refresh()  # тему могли сменить из меню виджета или трея
