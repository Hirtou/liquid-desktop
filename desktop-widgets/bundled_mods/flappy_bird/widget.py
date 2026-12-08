"""Flappy Bird (Aleteo) v2: pajarito que salta sobre el cristal de Liquid Desktop (API 1)."""
import datetime
import importlib
import math
import os
import random
import time

from PySide6.QtCore import QLocale, QPointF, QRectF, Qt, QTimer
from PySide6.QtGui import QColor, QFont, QLinearGradient, QPainter, QPainterPath, QPen, QPolygonF

from core import DesktopWidget, RADIUS as CORNER, activity, config, grid

import aleteo_i18n as i18n
import aleteo_logic as logic
import aleteo_sound as sound

# Liquid Desktop puede conservar en memoria módulos de una versión anterior: se recargan al cargar el widget.
for _module in (i18n, logic, sound):
    importlib.reload(_module)

HERE = os.path.dirname(os.path.abspath(__file__))

# colores del pájaro, estela (colores, sube) y detalles de cada skin
SKINS = {
    "sun": {"c": ("#FFD54A", "#F59E0B")},
    "mint": {"c": ("#7EE8B5", "#16A36E"), "trail": ("#B6F5D8", "#5FD3A0")},
    "sky": {"c": ("#8FD3FF", "#2F7FE0"), "trail": ("#FFFFFF", "#BFE6FF")},
    "night": {"c": ("#A99BFF", "#4B3AA8"), "trail": ("#E0D9FF", "#A99BFF")},
    "rainbow": {"c": ("#FF7AB6", "#7A5CFF"), "trail": ("#FF6B6B", "#FFD93D", "#6BCB77", "#4D96FF", "#B15CFF")},
    "fire": {"c": ("#FFB547", "#E8341C"), "trail": ("#FF9F1C", "#FF4D2D", "#FFD166"), "rise": True},
    "ice": {"c": ("#E6F7FF", "#55A9F0"), "trail": ("#FFFFFF", "#CFEFFF", "#8FD3FF"), "rise": False},
    "gold": {"c": ("#FFF0A0", "#D49A00"), "trail": ("#FFE27A", "#FFFFFF", "#FFC400"), "crown": True},
    "neon": {"c": ("#6CFFF0", "#B100FF"), "trail": ("#00FFE0", "#FF2BD6"), "glow": True},
    "galaxy": {"c": ("#7AF0FF", "#3B1B8F"), "trail": ("#FFFFFF", "#9AF0FF", "#FF9AF0", "#FFE27A"), "stars": True},
}
ITEM_COLORS = {"shield": "#38BDF8", "slow": "#A78BFA", "double": "#FB7185"}
ITEM_MARKS = {"shield": "◆", "slow": "◷", "double": "×2"}

# aspecto de cada mundo: cielo de día, cielo de noche, suelo (día, noche), columna (3 tonos), brillo del borde
LOOK = {
    "meadow": {"sky": ("#69B7F5", "#FFD9B8"), "night": ("#17163F", "#563B78"), "ground": ("#69C58A", "#2D2257"),
               "pillar": ((120, 232, 220), (210, 255, 246), (76, 120, 214)), "edge": (255, 255, 255)},
    "wind": {"sky": ("#7AD6C4", "#F6F0B8"), "night": ("#0F2B3A", "#2F5A5A"), "ground": ("#4FA86A", "#1D3B33"),
             "pillar": ((140, 222, 120), (232, 255, 200), (56, 150, 92)), "edge": (255, 255, 235)},
    "ice": {"sky": ("#9ED8FF", "#F2FBFF"), "night": ("#10264A", "#3B5F8F"), "ground": ("#E8F5FF", "#27406B"),
            "pillar": ((190, 236, 255), (255, 255, 255), (110, 170, 232)), "edge": (255, 255, 255)},
    "volcano": {"sky": ("#7A2E2A", "#FF9A55"), "night": ("#2A0F14", "#7A2A1A"), "ground": ("#4A2C26", "#1F100E"),
                "pillar": ((96, 62, 60), (160, 108, 92), (44, 26, 32)), "edge": (255, 150, 60)},
    "galaxy": {"sky": ("#0B0B2E", "#4B2A7A"), "night": ("#04041A", "#2A1A5A"), "ground": ("#2B1F5C", "#150F33"),
               "pillar": ((255, 120, 230), (190, 170, 255), (70, 60, 200)), "edge": (255, 210, 255)},
}


def label(p, rect, text, size, color="#ffffff", bold=True, align=Qt.AlignCenter, shadow=True):
    font = QFont("Segoe UI")
    font.setPixelSize(size)
    font.setWeight(QFont.Bold if bold else QFont.Medium)
    p.setFont(font)
    flags = align | Qt.TextWordWrap
    if shadow:
        p.setPen(QColor(0, 0, 0, 90))
        p.drawText(rect.translated(0, 1.4), flags, text)
    p.setPen(QColor(color))
    p.drawText(rect, flags, text)


def mix_color(a, b, t):
    ca, cb = QColor(a), QColor(b)
    return QColor(int(ca.red() + (cb.red() - ca.red()) * t), int(ca.green() + (cb.green() - ca.green()) * t),
                  int(ca.blue() + (cb.blue() - ca.blue()) * t))


class AleteoWidget(DesktopWidget):
    SHAPES = {
        "square": ("Cuadrado", grid(2, 2)),
        "tall": ("Vertical", grid(2, 3)),
        "wide": ("Paisaje", grid(3, 2)),
    }

    def __init__(self, **kw):
        super().__init__(**kw)
        self.apply_shape()
        self.setFocusPolicy(Qt.StrongFocus)
        if not isinstance(self.cfg.get("save"), dict):
            self.cfg["save"] = {}
        self.ui_lang = "es"
        self.apply_lang()
        self.sounds = sound.Sfx(os.path.join(HERE, "sounds"), self, bool(self.cfg.get("sound", True)),
                                self.volume())
        self.game = self.new_game()
        self.particles = []     # [x, y, vx, vy, vida, color, gravedad, tamaño]
        self.texts = []         # [x, y, vida, texto]
        self.stage_banner = None      # [texto, vida] al entrar en un mundo nuevo
        self.stage_fade = [self.game.stage_key(), self.game.stage_key(), 1.0]   # mundo anterior, actual, avance
        self.result = None
        self.over_at = 0.0
        self.last = 0.0
        self.trail_time = 0.0
        self.timer = QTimer(self, interval=33, timeout=self.tick)

    # ---------- idioma ----------

    def host_lang(self):
        """Idioma de Liquid Desktop si lo expone; si no, el del sistema."""
        for name in ("lang", "language", "locale"):
            try:
                value = getattr(config, name, None)
                value = value() if callable(value) else value
                if not value and hasattr(config, "get"):
                    value = config.get(name)
                if isinstance(value, str) and value:
                    return i18n.normalize(value)
            except Exception:
                pass
        try:
            return i18n.normalize(QLocale.system().name())
        except Exception:
            return "es"

    def apply_lang(self):
        choice = self.cfg.get("lang", "auto")
        self.ui_lang = i18n.normalize(choice) if choice in i18n.CODES else self.host_lang()
        shapes = {}
        for key, (_, shape) in type(self).SHAPES.items():
            shapes[key] = (self.txt(key), shape)
        type(self).SHAPES = shapes

    def txt(self, key, **kw):
        return i18n.tr(self.ui_lang, key, **kw)

    def say_event(self, text):
        """Texto de un evento del juego: '@clave' o '@clave:arg' se traducen; lo demás va tal cual."""
        if not text.startswith("@"):
            return text
        key, _, arg = text[1:].partition(":")
        if key == "stage":
            idx = int(arg)
            return self.txt("banner", n=idx + 1, name=self.txt("stage_" + logic.STAGES[idx]))
        return self.txt(key)

    # ---------- medidas y progreso ----------

    def unit(self):
        return self.card().height() / logic.HEIGHT

    def world_width(self):
        return self.card().width() / self.unit()

    @property
    def save_data(self):
        return self.cfg["save"]

    def best(self):
        return self.save_data.get("best", {}).get(self.game.level, 0)

    def skin(self):
        name = self.cfg.get("skin", "sun")
        need = dict(logic.SKINS)
        return name if name in need and self.save_data.get("total_stars", 0) >= need[name] else "sun"

    def start_world(self):
        want = int(self.cfg.get("world", 0) or 0)
        return want if 0 <= want < logic.worlds_unlocked(self.save_data) else 0

    def new_game(self):
        return logic.Game(self.world_width(), self.cfg.get("level", "normal"), start_stage=self.start_world())

    # ---------- bucle ----------

    def run(self):
        if not self.timer.isActive():
            self.last = time.monotonic()
            self.timer.start()
        self.update()

    def tick(self):
        now = time.monotonic()
        dt, self.last = min(0.05, now - self.last), now
        if activity.covered(self):  # tapado, oculto o juego a pantalla completa: pausa
            self.game.pause()
            self.timer.stop()
            self.update()
            return
        self.game.step(dt)
        self.read_events()
        if self.game.state != "pause":
            self.emit_trail(now)
            for q in self.particles:
                q[0] += q[2] * dt
                q[1] += q[3] * dt
                q[3] += q[6] * dt
                q[4] -= dt
            for t in self.texts:
                t[1] -= 28 * dt
                t[2] -= dt
            if self.stage_banner:
                self.stage_banner[1] -= dt
                if self.stage_banner[1] <= 0:
                    self.stage_banner = None
            if self.stage_fade[2] < 1.0:
                self.stage_fade[2] = min(1.0, self.stage_fade[2] + dt / 1.2)
            self.particles = [q for q in self.particles if q[4] > 0]
            self.texts = [t for t in self.texts if t[2] > 0]
        if self.game.state in ("pause", "ready") or (self.game.state == "over" and not self.particles
                                                      and not self.texts):
            self.timer.stop()  # nada se mueve: no gastar procesador
        self.update()

    def burst(self, x, y, color, count, power, gravity=220.0):
        for _ in range(count):
            a, v = random.uniform(0, math.tau), random.uniform(power * 0.3, power)
            self.particles.append([x, y, math.cos(a) * v, math.sin(a) * v, random.uniform(0.3, 0.8), color,
                                   gravity, 2.4])

    def emit_trail(self, now):
        """Estela de las skins especiales mientras vuela."""
        style = SKINS[self.skin()]
        colors = style.get("trail")
        g = self.game
        if not colors or g.state != "play" or now - self.trail_time < 0.045:
            return
        self.trail_time = now
        rise = style.get("rise")
        self.particles.append([g.x - 12, g.y + random.uniform(-4, 4), -70 - g.speed() * 0.3,
                               random.uniform(-14, 14) + (-30 if rise else 0), random.uniform(0.35, 0.7),
                               random.choice(colors), -40.0 if rise else 30.0, random.uniform(1.8, 3.4)])

    def read_events(self):
        events, self.game.events = self.game.events, []
        for kind, x, y, text in events:
            if kind == "flap":
                self.burst(x - 10, y + 4, "#ffffff", 3, 50)
            elif kind == "star":
                self.burst(x, y, "#FFE27A", 10, 110)
            elif kind == "power":
                self.burst(x, y, "#9AE6FF", 14, 130)
            elif kind == "saved":
                self.burst(x, y, "#7DD3FC", 18, 150)
            elif kind == "crash":
                self.burst(x, y, SKINS[self.skin()]["c"][0], 26, 170)
                self.end_game()
            elif kind == "stage":
                self.stage_fade[:] = [self.stage_fade[1], logic.STAGES[int(text.split(":")[1])], 0.0]
                self.stage_banner = [self.say_event(text), 2.4]
                self.sounds.play("stage")
                continue
            if kind in sound.NAMES:
                self.sounds.play(kind)
            if text:
                self.texts.append([x, y - 18, 0.9, self.say_event(text)])

    def end_game(self):
        self.result = logic.finish(self.save_data, self.game, datetime.date.today().toordinal())
        self.over_at = time.monotonic()
        config.save()
        if self.result["record"] or self.result["unlocked"] or self.result["world"]:
            QTimer.singleShot(500, lambda: self.sounds.play("record"))

    def restart(self):
        self.game = self.new_game()
        self.particles, self.texts, self.stage_banner, self.result = [], [], None, None
        self.stage_fade = [self.game.stage_key(), self.game.stage_key(), 1.0]
        self.timer.stop()
        self.update()

    def action(self):
        """Clic en la zona de juego, Espacio o flecha arriba."""
        if self.game.state == "over":
            if time.monotonic() - self.over_at > 0.7:  # para no saltarse el resultado sin querer
                self.restart()
            return
        self.game.flap()
        self.run()

    def toggle_pause(self):
        if self.game.state == "play":
            self.game.pause()
            self.update()
        elif self.game.state == "pause":
            self.game.state = "play"
            self.run()

    # ---------- mouse y teclado ----------

    def click(self, pos):
        if activity.editing:  # «Mover widgets»: se arrastra desde cualquier punto
            return False
        card, k = self.card(), self.unit()
        x, y = (pos.x() - card.left()) / k, (pos.y() - card.top()) / k
        if not (0 <= x <= self.world_width() and 0 <= y <= logic.HEIGHT):
            return False
        self.setFocus()
        self.activateWindow()
        if y < logic.HEADER:
            if self.pin_rect().adjusted(-4, -4, 4, 4).contains(QPointF(x, y)):
                self.toggle_pin()
                return True
            if self.pause_rect().adjusted(-4, -4, 4, 4).contains(QPointF(x, y)) and \
                    self.game.state in ("play", "pause"):
                self.toggle_pause()
                return True
            return self.pinned_on()  # la franja de arriba sirve para arrastrar, salvo si está fijado
        self.action()
        return True

    # ---------- fijar (como en Block Blast): fijado, el widget no se arrastra ----------

    def pinned_on(self):
        return bool(self.cfg.get("locked", False))

    def toggle_pin(self):
        self.cfg["locked"] = not self.pinned_on()
        config.save()
        self.update()

    def pin_rect(self):
        return QRectF(self.world_width() - 40, 4, 30, 30)  # как в Block Blast: 30 px

    def pause_rect(self):
        return QRectF(self.world_width() - 74, 4, 30, 30)

    def mouseDoubleClickEvent(self, event):
        self.mousePressEvent(event)  # en un juego de clics rápidos, el segundo clic también cuenta

    def keyPressEvent(self, event):
        if event.isAutoRepeat():
            return
        if event.key() in (Qt.Key_Space, Qt.Key_Up):
            self.action()
        elif event.key() in (Qt.Key_P, Qt.Key_Escape):
            self.toggle_pause()
        else:
            super().keyPressEvent(event)

    def focusOutEvent(self, event):
        self.game.pause()
        self.update()
        super().focusOutEvent(event)

    def jelly_busy(self):
        return self.game.state == "play"

    def hideEvent(self, event):
        if hasattr(self, "game"):
            self.game.pause()
            self.timer.stop()
        super().hideEvent(event)

    # ---------- menú y tamaño ----------

    def set_shape(self, name):
        super().set_shape(name)
        self.restart()

    def set_level(self, name):
        self.cfg["level"] = name
        config.save()
        self.restart()

    def set_world(self, index):
        self.cfg["world"] = index
        config.save()
        self.restart()

    def set_skin(self, name):
        self.cfg["skin"] = name
        config.save()
        self.flat_key = None
        self.update()
        if self.pinned:
            self.push()

    def set_lang(self, code):
        self.cfg["lang"] = code
        config.save()
        self.apply_lang()
        self.update()

    VOLUMES = (10, 25, 50, 100)  # громкость, %

    def volume(self):
        try:
            v = float(self.cfg.get("volume", 25))
        except (TypeError, ValueError):
            v = 25
        return max(0.0, min(1.0, v / 100))

    def set_sound(self, on):
        self.cfg["sound"] = bool(on)
        self.sounds.enabled = bool(on)
        config.save()

    def set_volume(self, percent):
        self.cfg["volume"] = percent
        self.set_sound(True)
        self.sounds.set_volume(percent / 100)
        self.sounds.play("score")  # сразу слышно, как громко

    def clear_progress(self):
        self.cfg["save"] = {}
        self.cfg["world"] = 0
        config.save()
        self.restart()

    def add_actions(self, menu):
        if self.game.state in ("play", "pause"):
            menu.addAction(self.txt("m_continue") if self.game.state == "pause" else self.txt("m_pause"),
                           self.toggle_pause)
        menu.addAction(self.txt("m_unpin") if self.pinned_on() else self.txt("m_pin"), self.toggle_pin)
        menu.addAction(self.txt("m_new"), self.restart)
        levels = menu.addMenu(self.txt("m_level"))
        for key in logic.LEVELS:
            a = levels.addAction(self.txt(key), lambda k=key: self.set_level(k))
            a.setCheckable(True)
            a.setChecked(key == self.game.level)
        worlds = menu.addMenu(self.txt("m_world"))
        open_worlds = logic.worlds_unlocked(self.save_data)
        for i, key in enumerate(logic.STAGES):
            name = f"{i + 1}. {self.txt('stage_' + key)}"
            a = worlds.addAction(name if i < open_worlds else self.txt("locked", name=name),
                                 lambda n=i: self.set_world(n))
            a.setCheckable(True)
            a.setChecked(i == self.start_world())
            a.setEnabled(i < open_worlds)
        skins_menu = menu.addMenu(self.txt("m_bird"))
        total = self.save_data.get("total_stars", 0)
        for key, need in logic.SKINS:
            name = self.txt("skin_" + key)
            a = skins_menu.addAction(name if total >= need else self.txt("need", name=name, n=need - total),
                                     lambda k=key: self.set_skin(k))
            a.setCheckable(True)
            a.setChecked(key == self.skin())
            a.setEnabled(total >= need)
        vol = menu.addMenu(self.txt("m_sound"))
        a = vol.addAction(self.txt("m_sound_off"), lambda: self.set_sound(False))
        a.setCheckable(True)
        a.setChecked(not self.sounds.enabled)
        now = round(self.volume() * 100)
        for pct in self.VOLUMES:
            a = vol.addAction(f"{pct}%", lambda v=pct: self.set_volume(v))
            a.setCheckable(True)
            a.setChecked(self.sounds.enabled and pct == now)
        langs = menu.addMenu(self.txt("m_lang"))
        current = self.cfg.get("lang", "auto")
        auto = langs.addAction(self.txt("auto"), lambda: self.set_lang("auto"))
        auto.setCheckable(True)
        auto.setChecked(current not in i18n.CODES)
        for code, name in i18n.LANGS:
            a = langs.addAction(name, lambda c=code: self.set_lang(c))
            a.setCheckable(True)
            a.setChecked(current == code)
        reset = menu.addMenu(self.txt("m_reset"))
        reset.addAction(self.txt("m_reset_yes"), self.clear_progress)

    # ---------- dibujo ----------

    def paintEvent(self, event):
        super().paintEvent(event)  # cristal nativo
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        card, k = QRectF(self.card()), self.unit()
        clip = QPainterPath()
        clip.addRoundedRect(card, CORNER, CORNER)
        p.setClipPath(clip)
        p.translate(card.topLeft())
        p.scale(k, k)
        w, g = self.world_width(), self.game
        self.draw_sky(p, w)
        for pillar in g.pillars:
            self.draw_pillar(p, pillar)
        for hazard in g.hazards:
            self.draw_hazard(p, hazard, w)
        for item in g.items:
            self.draw_item(p, item)
        self.draw_ground(p, w)
        if g.state != "ready":  # en el inicio se dibuja sobre el panel
            self.draw_bird(p, g.x, g.y, g.vy)
        p.setPen(Qt.NoPen)
        for x, y, _, _, life, color, _, size in self.particles:
            c = QColor(color)
            c.setAlphaF(max(0.0, min(1.0, life * 2)))
            p.setBrush(c)
            p.drawEllipse(QPointF(x, y), size, size)
        for x, y, _, text in self.texts:
            label(p, QRectF(x - 60, y - 10, 120, 20), text, 13)
        self.draw_header(p, w)
        if self.stage_banner:
            text, life = self.stage_banner
            p.setOpacity(max(0.0, min(1.0, life * 1.5)))
            label(p, QRectF(8, logic.HEADER + 22, w - 16, 54), text, 20, "#FFE27A")
            p.setOpacity(1.0)
        if g.state == "ready":
            self.draw_ready(p, w)
        elif g.state == "pause":
            self.panel(p, w, 86, self.txt("paused"), [self.txt("resume")])
        elif g.state == "over":
            self.draw_over(p, w)

    def world_look(self):
        """Aspecto del mundo actual mezclado con el anterior mientras dura la transición."""
        before, now, t = self.stage_fade
        return LOOK[before], LOOK[now], t

    def draw_sky(self, p, w):
        night = bool(self.dark)
        old, new, t = self.world_look()
        which = "night" if night else "sky"
        sky = QLinearGradient(0, 0, 0, logic.HEIGHT)
        for at in (0, 1):
            c = mix_color(old[which][at], new[which][at], t)
            c.setAlpha(175)  # deja ver el cristal
            sky.setColorAt(at, c)
        p.fillRect(QRectF(0, 0, w, logic.HEIGHT), sky)
        self.draw_decor(p, w, self.stage_fade[1] if t > 0.5 else self.stage_fade[0], night)

    def draw_decor(self, p, w, stage, night):
        g = self.game
        p.setPen(Qt.NoPen)
        if stage == "meadow":
            p.setBrush(QColor(255, 255, 255, 200 if night else 120))
            for i in range(7):
                x = (i * 97 + 30 - g.scroll * (0.08 if night else 0.18)) % (w + 80) - 40
                y = 55 + (i * 71) % 190
                if night:
                    p.drawEllipse(QPointF(x, y), 1.4, 1.4)
                elif i % 2 == 0:
                    for dx, dy, r in ((0, 0, 14), (15, -6, 17), (31, 1, 12)):
                        p.drawEllipse(QPointF(x + dx, y + dy), r, r * 0.72)
        elif stage == "wind":
            p.setBrush(QColor(255, 255, 255, 110))
            for i in range(9):  # rachas de viento
                x = (i * 83 - g.scroll * (0.9 + i % 3 * 0.3)) % (w + 120) - 60
                y = 60 + (i * 53) % 230
                p.drawRoundedRect(QRectF(x, y, 34 + i % 3 * 12, 2.2), 1.1, 1.1)
            p.setBrush(QColor("#B7E88C"))
            for i in range(6):  # hojas
                x = (i * 131 - g.scroll * 0.7 - g.time * 20) % (w + 60) - 30
                y = 70 + (i * 61 + math.sin(g.time * 2 + i) * 14) % 210
                p.drawEllipse(QPointF(x, y), 4.5, 2.2)
        elif stage == "ice":
            p.setBrush(QColor(255, 255, 255, 220))
            for i in range(16):  # nieve
                x = (i * 47 - g.scroll * 0.25 + math.sin(g.time * 1.5 + i) * 8) % (w + 20)
                y = (i * 59 + g.time * (22 + i % 4 * 9)) % (logic.HEIGHT - 30) + 10
                p.drawEllipse(QPointF(x, y), 1.6 + i % 3 * 0.5, 1.6 + i % 3 * 0.5)
        elif stage == "volcano":
            glow = QLinearGradient(0, logic.HEIGHT * 0.5, 0, logic.FLOOR)
            glow.setColorAt(0, QColor(255, 120, 40, 0))
            glow.setColorAt(1, QColor(255, 120, 40, 120))
            p.fillRect(QRectF(0, logic.HEIGHT * 0.5, w, logic.FLOOR - logic.HEIGHT * 0.5), glow)
            p.setBrush(QColor(255, 190, 90, 220))
            for i in range(14):  # brasas que suben
                x = (i * 61 - g.scroll * 0.3) % (w + 20)
                y = logic.FLOOR - ((i * 47 + g.time * (26 + i % 5 * 8)) % (logic.FLOOR - 40))
                p.drawEllipse(QPointF(x, y), 1.5 + i % 2, 1.5 + i % 2)
        else:  # galaxy
            for i in range(26):
                x = (i * 53 - g.scroll * (0.05 + i % 4 * 0.05)) % (w + 10)
                y = 40 + (i * 79) % 280
                p.setBrush(QColor(255, 255, 255, 120 + int(100 * abs(math.sin(g.time * 2 + i)))))
                p.drawEllipse(QPointF(x, y), 1 + i % 3 * 0.4, 1 + i % 3 * 0.4)
            px = (w * 0.78 - g.scroll * 0.04) % (w + 80) - 20
            p.setBrush(QColor(150, 110, 255, 120))
            p.drawEllipse(QPointF(px, 110), 22, 22)
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(255, 200, 255, 130), 2))
            p.drawEllipse(QPointF(px, 110), 34, 8)

    def draw_pillar(self, p, pillar):
        """Columnas del mundo al que pertenecen; el hielo lleva carámbanos y el volcán, brasas."""
        look, x = LOOK[pillar["stage"]], pillar["x"]
        c1, c2, c3 = look["pillar"]
        edge = look["edge"]
        for top_side, (y1, y2) in ((True, (-14, pillar["top"])), (False, (pillar["bottom"], logic.FLOOR + 14))):
            fill = QLinearGradient(x, 0, x + logic.PILLAR, 0)
            fill.setColorAt(0, QColor(*c1, 235))
            fill.setColorAt(0.35, QColor(*c2, 235))
            fill.setColorAt(1, QColor(*c3, 235))
            p.setBrush(fill)
            p.setPen(QPen(QColor(*edge, 190), 1.4))
            p.drawRoundedRect(QRectF(x, y1, logic.PILLAR, max(0, y2 - y1)), 13, 13)
            border = y2 if top_side else y1          # borde que da al hueco
            sign = -1 if top_side else 1             # hacia dentro de la columna
            p.setPen(Qt.NoPen)
            if pillar["stage"] == "ice":              # puntas de hielo: las puntas tocan el borde real
                p.setBrush(QColor(255, 255, 255, 235))
                for i in range(4):
                    sx = x + 4 + i * 10.5
                    p.drawPolygon(QPolygonF([QPointF(sx, border), QPointF(sx + 9, border),
                                             QPointF(sx + 4.5, border + sign * 11)]))
            elif pillar["stage"] == "volcano":        # grietas de lava
                p.setBrush(QColor(255, 140, 40, 230))
                p.drawRoundedRect(QRectF(x + 7, border + sign * 5 - (0 if sign > 0 else 3), logic.PILLAR - 14, 3),
                                  1.5, 1.5)
                p.setBrush(QColor(255, 200, 80, 160))
                p.drawEllipse(QPointF(x + 14, border + sign * 22), 2, 2)
                p.drawEllipse(QPointF(x + 33, border + sign * 36), 2.5, 2.5)
            else:
                p.setBrush(QColor(*edge, 220))
                p.drawRoundedRect(QRectF(x + 7, border + (-6 if top_side else 3), logic.PILLAR - 14, 3), 1.5, 1.5)
        if pillar["amp"]:  # el hueco se mueve: flechitas de guía en el borde
            mid = (pillar["top"] + pillar["bottom"]) / 2
            p.setBrush(QColor(255, 255, 255, 170))
            p.drawPolygon(QPolygonF([QPointF(x + 23, mid - 7), QPointF(x + 28, mid - 2), QPointF(x + 18, mid - 2)]))
            p.drawPolygon(QPolygonF([QPointF(x + 23, mid + 7), QPointF(x + 28, mid + 2), QPointF(x + 18, mid + 2)]))

    def draw_hazard(self, p, h, w):
        x, y, g = h["x"], h["y"], self.game
        if h["kind"] == "blade":        # cuchilla giratoria de hielo
            p.save()
            p.translate(x, y)
            p.rotate(g.time * 480)
            points = []
            for i in range(16):
                r = 15 if i % 2 == 0 else 7.5
                a = i * math.pi / 8
                points.append(QPointF(math.cos(a) * r, math.sin(a) * r))
            p.setPen(QPen(QColor(255, 255, 255, 230), 1.2))
            p.setBrush(QColor(190, 228, 250, 240))
            p.drawPolygon(QPolygonF(points))
            p.setBrush(QColor(70, 120, 190))
            p.drawEllipse(QPointF(0, 0), 3.5, 3.5)
            p.restore()
        elif h["kind"] == "orb":         # mina pulsante
            pulse = 1 + 0.14 * math.sin(g.time * 7 + x * 0.05)
            r = h["r"] * pulse
            p.setPen(QPen(QColor(255, 190, 255, 230), 1.6))
            for i in range(8):
                a = i * math.pi / 4 + g.time
                p.drawLine(QPointF(x + math.cos(a) * r, y + math.sin(a) * r),
                           QPointF(x + math.cos(a) * (r + 5), y + math.sin(a) * (r + 5)))
            p.setBrush(QColor(190, 60, 255, 240))
            p.drawEllipse(QPointF(x, y), r, r)
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(255, 255, 255, 220))
            p.drawEllipse(QPointF(x - r * 0.3, y - r * 0.3), r * 0.28, r * 0.28)
        elif h["warn"] > 0:              # aviso del cometa/bola de fuego
            blink = int(g.time * 10) % 2
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(255, 70, 50, 235 if blink else 150))
            p.drawPolygon(QPolygonF([QPointF(w - 12, y - 13), QPointF(w - 1, y + 9), QPointF(w - 23, y + 9)]))
            label(p, QRectF(w - 26, y - 9, 28, 20), "!", 13, shadow=False)
        else:                            # bola de fuego con cola
            for i, (dx, r, alpha) in enumerate(((26, 4, 70), (17, 6, 110), (8, 8, 160))):
                p.setPen(Qt.NoPen)
                p.setBrush(QColor(255, 130 + i * 20, 30, alpha))
                p.drawEllipse(QPointF(x + dx, y), r, r * 0.9)
            p.setBrush(QColor(255, 90, 30))
            p.setPen(QPen(QColor(255, 235, 150, 230), 1.4))
            p.drawEllipse(QPointF(x, y), h["r"], h["r"])
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(255, 240, 160))
            p.drawEllipse(QPointF(x - 2, y - 2), 4, 4)

    def draw_item(self, p, item):
        x, y = item["x"], item["y"] + math.sin(self.game.time * 5 + item["x"] * 0.03) * 1.5
        p.setPen(QPen(QColor("#ffffff"), 1.4))
        if item["kind"] == "star":
            points = [QPointF(x + math.cos(-math.pi / 2 + i * math.pi / 5) * (9 if i % 2 == 0 else 4),
                              y + math.sin(-math.pi / 2 + i * math.pi / 5) * (9 if i % 2 == 0 else 4))
                      for i in range(10)]
            p.setBrush(QColor("#FFD23F"))
            p.drawPolygon(QPolygonF(points))
        else:
            p.setBrush(QColor(ITEM_COLORS[item["kind"]]))
            p.drawEllipse(QPointF(x, y), 11, 11)
            label(p, QRectF(x - 12, y - 12, 24, 23), ITEM_MARKS[item["kind"]], 12, shadow=False)

    def draw_ground(self, p, w):
        old, new, t = self.world_look()
        index = 1 if self.dark else 0
        p.fillRect(QRectF(0, logic.FLOOR, w, logic.HEIGHT - logic.FLOOR),
                   mix_color(old["ground"][index], new["ground"][index], t))
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(255, 255, 255, 60))
        offset = self.game.scroll % 28
        for i in range(int(w // 28) + 2):
            p.drawEllipse(QPointF(i * 28 - offset, logic.FLOOR + 9), 7, 3)

    def draw_bird(self, p, x, y, vy):
        g = self.game
        style = SKINS[self.skin()]
        light, deep = style["c"]
        if self.skin() == "rainbow":  # el arcoíris cambia de color con el tiempo
            light = QColor.fromHslF((g.time * 0.6) % 1.0, 0.9, 0.68).name()
            deep = QColor.fromHslF((g.time * 0.6 + 0.25) % 1.0, 0.85, 0.5).name()
        if g.safe > 0 and int(g.time * 10) % 2:
            return  # parpadea mientras está protegido
        p.save()
        p.translate(x, y)
        if style.get("glow"):
            pulse = 0.5 + 0.5 * math.sin(g.time * 6)
            p.setPen(QPen(QColor(0, 255, 224, int(120 + 100 * pulse)), 2.2))
            p.setBrush(QColor(255, 43, 214, int(30 + 40 * pulse)))
            p.drawEllipse(QPointF(0, 0), 21, 21)
        if g.shield:
            p.setPen(QPen(QColor(125, 211, 252, 220), 2))
            p.setBrush(QColor(125, 211, 252, 55))
            p.drawEllipse(QPointF(0, 0), 20, 20)
        p.rotate(max(-25.0, min(55.0, vy * 0.13)))
        body = QLinearGradient(0, -13, 0, 13)
        body.setColorAt(0, QColor(light))
        body.setColorAt(1, QColor(deep))
        p.setPen(QPen(QColor(255, 255, 255, 220), 1.4))
        p.setBrush(body)
        crest = QPainterPath(QPointF(-4, -11))  # copete y cola propios
        crest.quadTo(-3, -22, 7, -19)
        crest.quadTo(1, -17, 3, -11)
        p.drawPath(crest)
        p.drawPolygon(QPolygonF([QPointF(-11, -2), QPointF(-21, -8), QPointF(-18, 0), QPointF(-21, 7),
                                 QPointF(-11, 4)]))
        p.drawEllipse(QPointF(0, 0), 13.5, 12.5)
        if style.get("stars"):  # galaxia: puntitos de estrellas en el cuerpo
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(255, 255, 255, 230))
            for dx, dy in ((-5, 4), (1, 7), (-8, -3), (3, -9)):
                p.drawEllipse(QPointF(dx, dy), 1.1, 1.1)
        p.setPen(QPen(QColor(255, 255, 255, 220), 1.4))
        p.setBrush(QColor(255, 255, 255, 190))
        flap = -7 if vy < -60 else 4
        wing = QPainterPath(QPointF(-9, 1))
        wing.quadTo(-4, 1 + flap * 1.6, 4, 2)
        wing.quadTo(-2, 8, -9, 1)
        p.drawPath(wing)
        if style.get("crown"):  # el oro lleva corona
            p.setPen(QPen(QColor(255, 255, 255, 230), 1))
            p.setBrush(QColor("#FFC400"))
            p.drawPolygon(QPolygonF([QPointF(-5, -12), QPointF(-6, -21), QPointF(-2, -17), QPointF(1, -23),
                                     QPointF(4, -17), QPointF(8, -21), QPointF(7, -12)]))
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#ffffff"))
        p.drawEllipse(QPointF(5.5, -4), 4.2, 4.6)
        p.setBrush(QColor("#17151F"))
        if g.state == "over":
            p.setPen(QPen(QColor("#17151F"), 1.5))
            p.drawLine(QPointF(3.5, -6), QPointF(7.5, -2))
            p.drawLine(QPointF(3.5, -2), QPointF(7.5, -6))
        else:
            p.drawEllipse(QPointF(6.8, -3.8), 2.1, 2.3)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#FF7A3D"))
        p.drawPolygon(QPolygonF([QPointF(10, 0), QPointF(19, 2.5), QPointF(10, 6)]))
        p.restore()

    def draw_header(self, p, w):
        g = self.game
        p.fillRect(QRectF(0, 0, w, logic.HEADER), QColor(10, 12, 30, 90))
        label(p, QRectF(14, 0, 90, logic.HEADER), f"★ {g.stars}", 14, "#FFE27A", align=Qt.AlignVCenter)
        label(p, QRectF(w / 2 - 50, 0, 100, logic.HEADER), str(g.score), 24)
        if g.state in ("play", "pause"):
            label(p, self.pause_rect().adjusted(0, -6, 0, 6), "▶" if g.state == "pause" else "❚❚", 13)
        else:
            label(p, QRectF(w - 142, 0, 96, logic.HEADER), self.txt("best_hdr", n=self.best()), 12,
                  align=Qt.AlignVCenter | Qt.AlignRight)
        self.draw_pin(p)
        active = [(self.txt("slow_short"), g.slow) if g.slow > 0 else None,
                  (self.txt("x2"), g.double) if g.double > 0 else None]
        texts = " · ".join(f"{n} {math.ceil(left)}s" for n, left in filter(None, active))
        if texts:
            label(p, QRectF(0, logic.HEADER + 3, w, 18), texts, 12)

    def draw_pin(self, p):
        """Кнопка-булавка, как в Block Blast: жёлтая — закреплён, полупрозрачная и наклонённая — нет."""
        pr, on = self.pin_rect(), self.pinned_on()
        p.save()
        p.setPen(Qt.NoPen)
        # цвета Block Blast (kit.ink светлой надписи: шапка игры всегда тёмная)
        p.setBrush(QColor("#ffc93c") if on else QColor(237, 237, 240, 30))
        p.drawEllipse(pr)
        ink = QColor("#3a2a00") if on else QColor(237, 237, 240, 140)
        p.translate(pr.center())
        p.rotate(0 if on else 35)
        p.setPen(QPen(ink, 2.2, Qt.SolidLine, Qt.RoundCap))
        p.drawLine(QPointF(0, 1), QPointF(0, 9))
        p.setPen(Qt.NoPen)
        p.setBrush(ink)
        p.drawRoundedRect(QRectF(-5, -9, 10, 6), 2, 2)
        p.drawRoundedRect(QRectF(-3, -4, 6, 6), 1.5, 1.5)
        p.drawRoundedRect(QRectF(-6.5, 1.2, 13, 2.4), 1.2, 1.2)
        p.restore()

    def panel(self, p, w, height, title, lines):
        """lines: textos o (texto, destacado)."""
        width = min(w - 24, 268)
        box = QRectF((w - width) / 2, (logic.HEIGHT - height) / 2 + 8, width, height)
        p.setPen(QPen(QColor(255, 255, 255, 110), 1.2))
        p.setBrush(QColor(16, 17, 38, 205))
        p.drawRoundedRect(box, 18, 18)
        label(p, QRectF(box.left(), box.top() + 8, box.width(), 30), title, 21)
        y = box.top() + 42
        for line in lines:
            text, hot = line if isinstance(line, tuple) else (line, False)
            label(p, QRectF(box.left() + 8, y, box.width() - 16, 19), text, 12,
                  "#FFE27A" if hot else "#E4E6F5", bold=False)
            y += 19

    def draw_ready(self, p, w):
        day = datetime.date.today().toordinal()
        done = self.save_data.get("challenge_day") == day
        g = self.game
        level = self.txt(g.level)
        goal = (self.txt("challenge_done"), True) if done else (self.txt("challenge", n=logic.challenge(day)), False)
        lines = [self.txt("tap"),
                 self.txt("level_best", level=level, best=self.best()),
                 self.txt("world_line", n=g.start_stage + 1, name=self.txt("stage_" + g.stage_key())),
                 goal,
                 self.txt("games_stars", g=self.save_data.get("games", 0), s=self.save_data.get("total_stars", 0))]
        if self.pinned:
            lines[0] = self.txt("use_move")
        self.panel(p, w, 146, self.txt("title"), lines)
        # el pajarito queda a la vista por encima del panel
        self.draw_bird(p, w / 2, 78, 0)

    def draw_over(self, p, w):
        g, result = self.game, self.result or {}
        medal = logic.medal(g.score)
        lines = [self.txt("points_best", s=g.score, b=self.best()),
                 self.txt("stars_line", n=g.stars),
                 self.txt("medal", m=self.txt(medal)) if medal else self.txt("medal_hint")]
        if result.get("record"):
            lines.append((self.txt("new_record"), True))
        if result.get("challenge"):
            lines.append((self.txt("challenge_won", n=logic.CHALLENGE_PRIZE), True))
        if result.get("unlocked"):
            names = ", ".join(self.txt("skin_" + key) for key in result["unlocked"])
            lines.append((self.txt("unlocked", names=names), True))
        if result.get("world"):
            lines.append((self.txt("world_unlocked", name=self.txt("stage_" + result["world"])), True))
        lines.append(self.txt("again"))
        self.panel(p, w, 52 + 19 * len(lines), self.txt("over"), lines)
