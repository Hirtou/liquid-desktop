"""Воздух: индекс качества и частицы по месту из виджета «Погода» (Open-Meteo, без ключа).
Данные модельные, не с датчика у дома: обновляются раз в час, запрашиваем раз в 30 минут."""
import applog
from lang import tr
import threading
import time

from PySide6.QtCore import QRectF, QTimer, Signal
from PySide6.QtGui import QColor, QPainter

from core import DesktopWidget, config, grid
from widgets import kit
from widgets.weather import get_json

URL = "https://air-quality-api.open-meteo.com/v1/air-quality"
LEVELS = [(20, tr("чистый"), "#4ade80"), (40, tr("хороший"), "#a3e635"), (60, tr("средний"), "#fbbf24"),
          (80, tr("плохой"), "#fb923c"), (100, tr("очень плохой"), "#f87171"), (10 ** 6, tr("опасный"), "#c084fc")]


def level(aqi):
    return next((text, QColor(color)) for limit, text, color in LEVELS if aqi <= limit)


class AirWidget(DesktopWidget):
    key = "air"
    title = tr("Воздух")
    description = tr("Качество воздуха и пыль PM2.5 там же, где погода")
    SHAPES = {"full": (tr("Полный"), grid(2, 1)), "ring": (tr("Кольцо"), grid(1, 1))}
    loaded = Signal(dict)
    cache = {}  # последний ответ на все копии: каталог не дёргает сервер на каждое открытие

    def __init__(self, **kw):
        super().__init__(**kw)
        self.apply_shape()
        self.data = AirWidget.cache.get("data", {})
        self.error = ""
        self.loaded.connect(self.show_data)
        self.timer = QTimer(self, interval=30 * 60 * 1000, timeout=self.refresh)
        self.timer.start()
        self.refresh()

    def add_actions(self, menu):
        menu.addAction(tr("Обновить"), lambda: self.refresh(force=True))

    def refresh(self, force=False):
        place = config.section("weather")
        if "lat" in place and "lon" in place:
            lat, lon = place["lat"], place["lon"]
        else:
            # город не выбран из списка: как «Погода» и «Солнце» — ищем по названию (по умолчанию Москва). Раньше
            # тут было «Сначала выбери город», хотя «Погода» рядом уже показывала Москву (проверка 26.11.2026).
            # Найденное запоминаем (на все копии) — не искать заново при каждом обновлении
            name = place.get("city") or tr("Москва")
            hit = AirWidget.cache.get("found")
            if not hit or hit[0] != name:
                if not getattr(self, "finding", False):
                    self.finding = True
                    threading.Thread(target=self._find, args=(name,), daemon=True).start()
                if not getattr(self, "wait_city", False):  # не нашли (нет сети) — ещё раз через минуту
                    self.wait_city = True
                    QTimer.singleShot(60 * 1000, self._city_retry)
                return
            self.found_city, lat, lon = hit[3], hit[1], hit[2]
        where = (round(lat, 3), round(lon, 3))
        # кэш — только для того же места: сменили город в «Погоде» — сразу новый запрос (раньше 25 минут
        # показывался воздух старого города, и «Воздух» не обновлялся вместе с погодой)
        if not force and AirWidget.cache.get("where") == where and time.time() - AirWidget.cache.get("time", 0) < 25 * 60:
            if self.data is not AirWidget.cache.get("data"):
                self.data, self.error = AirWidget.cache.get("data", {}), ""
                self.update()
            return
        if self.error == tr("Сначала выбери город в «Погоде»"):  # целиком: в переводах «Сначала» — другое слово
            self.error = ""
        threading.Thread(target=self._fetch, args=(lat, lon, where), daemon=True).start()

    def _find(self, city):
        """Фоновый поток: координаты города по названию -> воздух там. Не нашли — подсказка выбрать город."""
        try:
            from widgets.weather import find_places
            found = find_places(city)
        except Exception as ex:
            applog.error("air.AirWidget._find", ex)
            found = None
        self.finding = False
        if not found:
            self.error = tr("Сначала выбери город в «Погоде»")
            try:
                self.loaded.emit({"error": "city", "_where": None, "_keep": True})
            except RuntimeError:
                pass
            return
        f = found[0]
        self.found_city = f["city"]
        AirWidget.cache["found"] = (city, f["lat"], f["lon"], f["city"])
        self._fetch(f["lat"], f["lon"], (round(f["lat"], 3), round(f["lon"], 3)))

    def _city_retry(self):
        self.wait_city = False
        self.refresh()

    def retry(self):
        self.refresh(force=True)

    def _fetch(self, lat, lon, where=None):
        try:
            answer = get_json(URL, latitude=lat, longitude=lon, current="european_aqi,pm2_5,pm10,nitrogen_dioxide", timezone="auto")
            data = {k: answer["current"][k] for k in ("european_aqi", "pm2_5", "pm10", "nitrogen_dioxide")}
            if data["european_aqi"] is None:
                raise ValueError("нет данных")
        except Exception as ex:
            applog.error("air.AirWidget._fetch", ex)
            data = {"error": type(ex).__name__}
        data["_where"] = where
        try:
            self.loaded.emit(data)
        except RuntimeError:  # виджет уже закрыли
            pass

    def show_data(self, data):
        where = data.pop("_where", None)
        if data.pop("_keep", False):  # город не нашёлся — подсказка уже в self.error
            self.update()
            return
        if "error" in data:
            self.error = tr("нет связи ({})").format(data["error"])
            QTimer.singleShot(60 * 1000, self.retry)
        else:
            self.error = ""
            self.data = data
            AirWidget.cache.update(data=data, time=time.time(), where=where)
        self.update()

    def paintEvent(self, event):
        super().paintEvent(event)  # стекло
        p = QPainter(self)
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        r = QRectF(self.card())
        fg, dim, track = kit.ink(self)
        dark = bool(self.dark)
        d = self.data
        aqi = d.get("european_aqi")
        name, color = level(aqi) if aqi is not None else (tr("нет данных"), kit.GRAY)
        c, R, tile = kit.ring_tile(r)
        kit.ring(p, c, R, (aqi or 0) / 100, color, track)
        kit.ring_label(p, c, R, "—" if aqi is None else f"{aqi:.0f}", "AQI", fg, dim)
        if self.shape() == "ring":
            return
        x = tile.right() + 16
        w = r.right() - 16 - x
        cw = kit.chip(p, r, name, color, dark)
        kit.text(p, QRectF(x, r.top() + 14, w - cw - 6, 22), tr("Воздух"), fg, 16, "Segoe UI Semibold", elide=True)
        place = config.section("weather").get("city") or getattr(self, "found_city", "") or tr("Москва")
        kit.text(p, QRectF(x, r.top() + 40, w, 18), self.error or place, kit.RED if self.error else fg, 13, "Segoe UI Semibold", elide=True)
        col = w / 3
        rows = (("pm2_5", "PM2.5"), ("pm10", "PM10"), ("nitrogen_dioxide", "NO₂"))
        for i, (k, label) in enumerate(rows):
            value = d.get(k)
            cx = x + i * col
            kit.text(p, QRectF(cx, r.bottom() - 56, col, 26), "—" if value is None else f"{value:.0f}", fg, 22, "Bahnschrift SemiBold")
            kit.text(p, QRectF(cx, r.bottom() - 30, col, 14), label, dim, 11)
        kit.text(p, QRectF(x, r.top() + 60, w, 16), tr("мкг/м³, модель Open-Meteo"), dim, 11, elide=True)
