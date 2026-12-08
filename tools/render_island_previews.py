"""Картинки острова для каталога (вкладка «Остров») — настоящим кодом острова: те же шрифты, значки и раскладка.
Рисуется только содержимое капсулы (без стекла): стекло каталог кладёт сам, в цвет текущей темы.

    py -3.12 tools/render_island_previews.py <папка острова> <папка виджетов>

Выход: <папка виджетов>/island_previews/<пункт>_<язык>_<dark|light>_<small|big>.png (масштаб 2) и sizes.json —
размеры капсул в точках. Перерисовать после правок отрисовки острова."""
import json
import os
import sys
import time
import types

ISLAND, WIDGETS = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
OUT = os.path.join(WIDGETS, "island_previews")
os.makedirs(OUT, exist_ok=True)
sys.path.insert(0, ISLAND)
os.chdir(ISLAND)

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QImage, QPainter
from PySide6.QtWidgets import QApplication

app = QApplication([])
import island  # noqa: E402  (после QApplication: модуль создаёт шрифты и картинки)

SCALE = 2
H = island.H


class Fake:
    """Остров без окна: только поля, которые читают функции рисования. Методы берутся у island.Island."""

    def __getattr__(self, name):
        return types.MethodType(getattr(island.Island, name), self)


def make(state):
    f = Fake()
    f.buttons, f.bars, f.hanging = {}, {}, -100.0
    f.toast, f.wx, f.vol, f.view = None, None, None, None
    f.sense = types.SimpleNamespace(state={})
    for k, v in state.items():
        setattr(f, k, v)
    return f


import lang  # noqa: E402

now = time.time()
# примеры на каждом языке: имя и текст уведомления, город, погода, что делает помощник, раскладка
SAMPLES = {
    "ru": ("Аня", "Скинь фотки с выходных, пожалуйста", "Москва", "переменная облачность", "Правлю island.py",
           ("EN", "English")),
    "en": ("Anna", "Send me the photos from the weekend, please", "London", "partly cloudy", "Editing island.py",
           ("RU", "Русский")),
    "uk": ("Аня", "Скинь фото з вихідних, будь ласка", "Київ", "мінлива хмарність", "Редагую island.py",
           ("EN", "English")),
    "es": ("Ana", "Pásame las fotos del finde, porfa", "Madrid", "parcialmente nublado", "Editando island.py",
           ("EN", "English")),
}
CALL = {"color": "#5865F2", "since": now - 299, "app": "Discord", "open": True}


def views(code):
    name, text, city, sky, detail, (kb, kb_name) = SAMPLES[code]
    wx = {"code": 2, "is_day": 1, "temp": 5, "text": sky, "hi": 7, "lo": -1, "feels": 2, "city": city,
          "hours": [{"t": f"{h}:00", "code": c, "day": 1, "temp": t, "pop": pp}
                    for h, c, t, pp in ((15, 2, 5, 0), (16, 3, 4, 0), (17, 61, 3, 40), (18, 3, 2, 0), (19, 2, 1, 0))]}
    out = {  # пункт вкладки -> [(вид, функция, аргумент, размер, состояние)]
        "weather_idle": [("small", "draw_weather", False, island.SIZES[("weather", False)], {"wx": wx}),
                         ("big", "draw_weather", True, island.SIZES[("weather", True)], {"wx": wx})],
        "calls": [("small", "draw_call", False, island.SIZES[("call", False)], {}),
                  ("big", "draw_call", True, island.SIZES[("call", True)], {})],
        "notifications": [("big", "draw_toast", "notif", (island.TOASTS["notif"], island.TOAST_H["notif"]),
                           {"toast": {"kind": "notif", "title": name, "text": text, "app": "Telegram",
                                      "color": "#2AABEE"}})],
        "privacy": [("big", "draw_privacy", False, island.SIZES[("privacy", False)],
                     {"sense": types.SimpleNamespace(state={"mic": ["Discord"]})})],
        "layout_toast": [("big", "draw_toast", "layout", (island.TOASTS["layout"], H),
                          {"toast": {"kind": "layout", "code": kb, "name": kb_name}})],
    }
    for who in ("claude", "codex", "antigravity"):
        st = {"agent": (who, None, {"started": now - 193, "detail": detail})}
        out[who] = [("small", "draw_agent", False, island.SIZES[("agent", False)], st),
                    ("big", "draw_agent", True, island.SIZES[("agent", True)], st)]
    return out


sizes = {}
for code in SAMPLES:
    lang.LANG = code
    lang.EN = lang._load(os.path.join(ISLAND, f"lang_{code}.json")) if code != "ru" else {}
    for dark in (True, False):
        island.set_palette(dark)
        for key, vs in views(code).items():
            for kind, fn, arg, (w, h), state in vs:
                f = make(state)
                f.call_now = lambda: CALL
                f.voice_levels = lambda: (0.55, 0.0)
                f.state_of = lambda what: "edit"
                img = QImage(int(w * SCALE), int(h * SCALE), QImage.Format_ARGB32_Premultiplied)
                img.fill(Qt.transparent)
                p = QPainter(img)
                p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing | QPainter.SmoothPixmapTransform)
                p.scale(SCALE, SCALE)
                getattr(f, fn)(p, QRectF(0, 0, w, h), arg)
                p.end()
                img.save(os.path.join(OUT, f"{key}_{code}_{'dark' if dark else 'light'}_{kind}.png"))
                sizes.setdefault(key, {})[kind] = [w, h]
with open(os.path.join(OUT, "sizes.json"), "w", encoding="utf-8") as fh:
    json.dump(sizes, fh, ensure_ascii=False, indent=1)
print("готово:", OUT)
os._exit(0)
