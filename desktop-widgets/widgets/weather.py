"""Погода с open-meteo.com (бесплатно, без ключа): сейчас, по часам на 12 часов, на 3 дня и подробности —
ощущается, давление, ветер с порывами, осадки, УФ, восход и закат."""
import applog
from lang import LANG, tr
import json
import math
import os
import ssl
import time
import threading
import urllib.error
import urllib.parse
import urllib.request
from datetime import date, datetime, timedelta, timezone

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtGui import QFont, QFontMetricsF
from PySide6.QtWidgets import (QGridLayout, QHBoxLayout, QInputDialog, QLabel, QLineEdit, QMessageBox, QVBoxLayout,
                               QWidget)

import icons
from core import ROOT, DesktopWidget, activity, chip_width, config, open_uri
from widgets import kit

# код погоды WMO -> описание (значки рисуются сами — icons.weather_kind)
CODES = {
    0: tr("ясно"), 1: tr("почти ясно"), 2: tr("переменная облачность"), 3: tr("пасмурно"), 45: tr("туман"), 48: tr("изморозь"),
    51: tr("морось"), 53: tr("морось"), 55: tr("сильная морось"), 56: tr("ледяная морось"), 57: tr("ледяная морось"),
    61: tr("небольшой дождь"), 63: tr("дождь"), 65: tr("ливень"), 66: tr("ледяной дождь"), 67: tr("ледяной дождь"),
    71: tr("небольшой снег"), 73: tr("снег"), 75: tr("сильный снег"), 77: tr("снежная крупа"),
    80: tr("ливень"), 81: tr("ливень"), 82: tr("сильный ливень"), 85: tr("снегопад"), 86: tr("сильный снегопад"),
    95: tr("гроза"), 96: tr("гроза с градом"), 99: tr("гроза с градом"),
}
DAYS = [tr("пн"), tr("вт"), tr("ср"), tr("чт"), tr("пт"), tr("сб"), tr("вс")]
WIND = [tr("С"), tr("СВ"), tr("В"), tr("ЮВ"), tr("Ю"), tr("ЮЗ"), tr("З"), tr("СЗ")]  # откуда дует


def valid_key(key):
    """Похоже ли на ключ API: одна строка без пробелов (а не, скажем, вставленный пример кода)."""
    return bool(key) and len(key) < 100 and not any(c.isspace() for c in key)


def get_json(url, timeout=10, **params):
    url += "?" + urllib.parse.urlencode(params)
    try:
        with urllib.request.urlopen(url, timeout=timeout) as r:
            return json.load(r)
    except urllib.error.URLError as ex:
        if not isinstance(ex.reason, ssl.SSLError):
            raise
        applog.warn(f"погода: https не прошёл ({ex.reason}) — пробую http: {url.split('?')[0]}")
    # у сервера бывает просроченный сертификат — тогда по http
    with urllib.request.urlopen(url.replace("https://", "http://", 1), timeout=timeout) as r:
        return json.load(r)


def _metar_now(m):
    """Сводка METAR -> (код погоды WMO для значка, описание по-русски)."""
    wx = (m.get("wxString") or "").upper()
    for key, code, text in (("TS", 95, tr("гроза")), ("SN", 73, tr("снег")), ("SG", 73, tr("снег")), ("GR", 96, tr("град")),
                            ("FZRA", 66, tr("ледяной дождь")), ("SHRA", 80, tr("ливень")), ("RA", 63, tr("дождь")),
                            ("DZ", 53, tr("морось")), ("FG", 45, tr("туман"))):
        if key in wx:
            return code, text
    haze = [t for k, t in (("BR", tr("дымка")), ("FU", tr("смог")), ("HZ", tr("мгла")), ("DU", tr("пыль"))) if k in wx]
    if haze:
        return 45, ", ".join(haze)
    cover = (m.get("cover") or "").upper()
    if cover in ("OVC", "BKN"):
        return 3, tr("облачно") if cover == "BKN" else tr("пасмурно")
    if cover == "SCT":
        return 2, tr("переменная облачность")
    if cover == "FEW":
        return 1, tr("почти ясно")
    return 0, tr("ясно")


_station_off = 0.0  # до какого времени не спрашивать станции (сервер не отвечал)


def fetch_station(lat, lon):
    """Реальные измерения ближайшей метеостанции — сводки METAR аэропортов (NOAA, без ключа).
    Модель (Open-Meteo) в горах ошибается на градусы; станция — то, что на самом деле. None — рядом нет или старая."""
    global _station_off
    # Сервер станций (NOAA) из части стран отвечает долго или не отвечает вовсе: погода ждала его по 10 с
    # при каждом обновлении, а журнал копил одинаковые ошибки. Не ответил — 30 минут без станции (только модель).
    if time.time() < _station_off:
        return None
    try:
        reports = get_json("https://aviationweather.gov/api/data/metar", timeout=5, format="json", hours=3,
                           bbox=f"{lat - 0.8:.2f},{lon - 1.1:.2f},{lat + 0.8:.2f},{lon + 1.1:.2f}")
    except Exception as _err:
        _station_off = time.time() + 30 * 60
        applog.warn(f"погода: метеостанции (NOAA) не ответили ({type(_err).__name__}) — 30 мин только модель")
        return None
    now = time.time()
    best = None
    for m in reports or []:
        if m.get("temp") is None or now - m.get("obsTime", 0) > 2.5 * 3600:
            continue
        km = math.hypot((m["lat"] - lat) * 111, (m["lon"] - lon) * 111 * math.cos(math.radians(lat)))
        if km <= 80 and (best is None or (km, -m["obsTime"]) < (best[0], -best[1]["obsTime"])):
            best = (km, m)
    if not best:
        return None
    km, m = best
    code, text = _metar_now(m)
    t, d = m["temp"], m.get("dewp")
    humidity = round(100 * math.exp(17.625 * d / (243.04 + d)) / math.exp(17.625 * t / (243.04 + t))) \
        if d is not None else None
    name = m.get("name", m["icaoId"]).split(",")[0].replace(" Intl", "")
    return {"temp": t, "code": code, "text": text, "humidity": humidity,
            "wind": (m.get("wspd") or 0) * 0.514,  # узлы -> м/с
            "visibility": m["visib"] * 1.609 if isinstance(m.get("visib"), (int, float)) else None,
            "station": tr("аэропорт ") + name.replace("Almaty", tr("Алматы")) if "Intl" in m.get("name", "") else name,
            "minutes": int((now - m["obsTime"]) // 60), "km": round(km),
            "lat": m["lat"], "lon": m["lon"], "elev": m.get("elev", 0)}


def now_values(data):
    """Погода «сейчас» в твоём месте.
    Станция в самом месте (до 5 км) — берём её как есть. Станция дальше — считаем модель для твоих координат
    и поправляем на ту ошибку, которую модель прямо сейчас делает на станции (там настоящий термометр);
    явления (дымка, облака, осадки) — со станции: на десятки км они общие. Станции нет — просто модель."""
    cur, st = data["current"], data.get("station")
    model = {"temp": cur["temperature_2m"], "code": cur["weather_code"], "text": CODES.get(cur["weather_code"], ""),
             "wind": cur["wind_speed_10m"], "humidity": cur["relative_humidity_2m"], "visibility": None,
             "is_day": cur.get("is_day", 1), "source": data.get("note", "") + tr("модель Open-Meteo")}
    fixed = data.get("fixed")
    if fixed:  # другой сайт (Яндекс, yr.no, OpenWeatherMap): «сейчас» — как он сказал, без станции
        return {**model, "text": fixed.get("text") or model["text"], "visibility": fixed.get("visibility"),
                "source": fixed["source"]}
    if not st:
        return model
    if st["km"] <= 5:
        return {**model, "temp": st["temp"], "code": st["code"], "text": st["text"], "wind": st["wind"],
                "humidity": st["humidity"], "visibility": st["visibility"],
                "source": tr("метеостанция {}, {} мин назад").format(st['station'], st['minutes'])}
    bias = st.get("bias", 0.0)
    return {**model, "temp": cur["temperature_2m"] + bias, "code": st["code"], "text": st["text"],
            "visibility": st["visibility"],
            "source": data.get("note", "") + tr("модель, поправка {:+.0f}° по станции {} ({} км, {} мин назад)").format(bias, st['station'], st['km'], st['minutes'])}


# Яндекс: состояние -> (код WMO для нашего значка, описание)
YANDEX = {
    "clear": (0, tr("ясно")), "partly-cloudy": (2, tr("малооблачно")), "cloudy": (3, tr("облачно с прояснениями")),
    "overcast": (3, tr("пасмурно")), "drizzle": (53, tr("морось")), "light-rain": (61, tr("небольшой дождь")),
    "rain": (63, tr("дождь")), "moderate-rain": (63, tr("дождь")), "heavy-rain": (65, tr("сильный дождь")),
    "continuous-heavy-rain": (65, tr("ливень")), "showers": (81, tr("ливень")), "wet-snow": (66, tr("дождь со снегом")),
    "light-snow": (71, tr("небольшой снег")), "snow": (73, tr("снег")), "snow-showers": (75, tr("снегопад")),
    "hail": (96, tr("град")), "thunderstorm": (95, tr("гроза")), "thunderstorm-with-rain": (95, tr("дождь с грозой")),
    "thunderstorm-with-hail": (96, tr("гроза с градом")),
}


YA_WIND = {"n": 0, "ne": 45, "e": 90, "se": 135, "s": 180, "sw": 225, "w": 270, "nw": 315}  # откуда дует -> градусы


def fetch_yandex(lat, lon, key):
    """Яндекс Погода по твоему ключу (API v2): сейчас, по часам и на 4 дня. -> данные в нашем виде или исключение."""
    url = "https://api.weather.yandex.ru/v2/forecast?" + urllib.parse.urlencode(
        {"lat": lat, "lon": lon, "lang": {"en": "en_US", "uk": "uk_UA", "es": "en_US"}.get(LANG, "ru_RU"), "limit": 4, "hours": "true"})
    req = urllib.request.Request(url, headers={"X-Yandex-Weather-Key": key, "X-Yandex-API-Key": key})
    with urllib.request.urlopen(req, timeout=10) as r:
        y = json.load(r)
    fact = y["fact"]
    code, text = YANDEX.get(fact.get("condition"), (3, fact.get("condition", "")))
    days = y.get("forecasts", [])
    daily = {"time": [], "weather_code": [], "temperature_2m_max": [], "temperature_2m_min": [],
             "precipitation_probability_max": [], "sunrise": [], "sunset": []}
    hourly = {"time": [], "temperature_2m": [], "weather_code": [], "precipitation_probability": [], "is_day": []}
    for f in days:
        part = f["parts"]["day"]
        daily["time"].append(f["date"])
        daily["weather_code"].append(YANDEX.get(part.get("condition"), (3, ""))[0])
        daily["temperature_2m_max"].append(part.get("temp_max", part.get("temp_avg", 0)))
        daily["temperature_2m_min"].append(f["parts"].get("night", part).get("temp_min", part.get("temp_min", 0)))
        daily["precipitation_probability_max"].append(part.get("prec_prob"))
        # восход и закат приходят как «06:35» — в виде Open-Meteo «дата T время»
        daily["sunrise"].append(f"{f['date']}T{f['sunrise']}" if f.get("sunrise") else "")
        daily["sunset"].append(f"{f['date']}T{f['sunset']}" if f.get("sunset") else "")
        rise, fall = f.get("sunrise", "06:00"), f.get("sunset", "18:00")
        for h in f.get("hours") or []:  # часы — уже по времени места
            hour = int(h["hour"])
            hourly["time"].append(f"{f['date']}T{hour:02d}:00")
            hourly["temperature_2m"].append(h.get("temp", 0))
            hourly["weather_code"].append(YANDEX.get(h.get("condition"), (3, ""))[0])
            hourly["precipitation_probability"].append(h.get("prec_prob"))
            hourly["is_day"].append(int(rise <= f"{hour:02d}:30" <= fall))
    if all(v is None for v in daily["precipitation_probability_max"]):
        del daily["precipitation_probability_max"]
    current = {"temperature_2m": fact["temp"], "weather_code": code, "wind_speed_10m": fact.get("wind_speed", 0),
               "relative_humidity_2m": fact.get("humidity"), "is_day": int(fact.get("daytime", "d") == "d"),
               "pressure_msl": fact["pressure_mm"] / 0.750062 if fact.get("pressure_mm") else fact.get("pressure_pa"),
               "wind_direction_10m": YA_WIND.get(fact.get("wind_dir")), "wind_gusts_10m": fact.get("wind_gust")}
    return {"current": current, "hourly": hourly if hourly["time"] else None, "daily": daily,
            "fixed": {"text": text, "feels": fact.get("feels_like"), "source": tr("Яндекс Погода")}}


# ---------- другие сайты: всё приводим к виду Open-Meteo (current / hourly / daily), коды погоды — WMO ----------

SOURCES = {"auto": tr("Open-Meteo + метеостанция"), "model": tr("Open-Meteo, только модель"),
           "metno": "MET Norway (yr.no)", "yandex": tr("Яндекс Погода"), "owm": "OpenWeatherMap"}
KEYS = {"yandex": "yandex_key", "owm": "owm_key"}  # каким сайтам нужен свой ключ и где он в настройках
# MET Norway требует, чтобы программа называла себя (без этого отвечает 403); личных данных тут нет
METNO_AGENT = "LiquidDesktopWidgets/1.0 github.com/Hirtou/liquid-desktop"


def current_source(cfg):
    """Откуда брать погоду. Без выбора — как раньше: Яндекс, если вписан ключ, иначе Open-Meteo со станцией.
    Выбран сайт с ключом, а ключа нет — тоже Open-Meteo."""
    source = cfg.get("source") or ("yandex" if valid_key(cfg.get("yandex_key")) else "auto")
    if source not in SOURCES or (source in KEYS and not valid_key(cfg.get(KEYS[source]))):
        return "auto"
    return source


def _pick_daily(days, count=4):
    """{дата: {"t": [...], "codes": [(час, код)], "pop": [...], "uv": [...]}} -> daily в виде Open-Meteo."""
    out = {"time": [], "weather_code": [], "temperature_2m_max": [], "temperature_2m_min": [],
           "precipitation_probability_max": [], "uv_index_max": []}
    for day in sorted(days)[:count]:
        d = days[day]
        out["time"].append(day)
        # погода дня — та, что около 14 часов (как пишут сайты), а не ночная
        out["weather_code"].append(min(d["codes"], key=lambda hc: abs(hc[0] - 14))[1] if d["codes"] else 3)
        out["temperature_2m_max"].append(max(d["t"]))
        out["temperature_2m_min"].append(min(d["t"]))
        out["precipitation_probability_max"].append(max(d["pop"]) if d["pop"] else None)
        out["uv_index_max"].append(max(d["uv"]) if d["uv"] else None)
    if all(v is None for v in out["precipitation_probability_max"]):
        del out["precipitation_probability_max"]
    if all(v is None for v in out["uv_index_max"]):
        del out["uv_index_max"]
    return out


YR = {"clearsky": 0, "fair": 1, "partlycloudy": 2, "cloudy": 3, "fog": 45, "lightrain": 61, "rain": 63, "heavyrain": 65,
      "lightrainshowers": 80, "rainshowers": 80, "heavyrainshowers": 82, "lightsleet": 66, "sleet": 66, "heavysleet": 67,
      "lightsleetshowers": 66, "sleetshowers": 66, "heavysleetshowers": 67, "lightsnow": 71, "snow": 73, "heavysnow": 75,
      "lightsnowshowers": 85, "snowshowers": 85, "heavysnowshowers": 86}


def yr_code(symbol):
    """Значок yr.no («partlycloudy_night») -> (код WMO, день ли)."""
    base = symbol.split("_")[0]
    code = 95 if "thunder" in base else YR.get(base, 3)
    return code, not symbol.endswith("_night")


def fetch_metno(lat, lon):
    """MET Norway (yr.no), без ключа: прогноз по часам на 9 дней. Время приходит в UTC — переводим в местное."""
    req = urllib.request.Request("https://api.met.no/weatherapi/locationforecast/2.0/complete?" +
                                 urllib.parse.urlencode({"lat": f"{lat:.4f}", "lon": f"{lon:.4f}"}),
                                 headers={"User-Agent": METNO_AGENT})
    with urllib.request.urlopen(req, timeout=10) as r:
        series = json.load(r)["properties"]["timeseries"]
    hourly = {"time": [], "temperature_2m": [], "weather_code": [], "precipitation_probability": [], "is_day": []}
    days = {}
    for s in series:
        t = datetime.fromisoformat(s["time"].replace("Z", "+00:00")).astimezone()
        det = s["data"]["instant"]["details"]
        nxt = s["data"].get("next_1_hours") or s["data"].get("next_6_hours") or {}
        symbol = (nxt.get("summary") or {}).get("symbol_code", "")
        code, is_day = yr_code(symbol) if symbol else (3, True)
        pop = (nxt.get("details") or {}).get("probability_of_precipitation")
        if "next_1_hours" in s["data"]:
            for k, v in (("time", t.strftime("%Y-%m-%dT%H:00")), ("temperature_2m", det["air_temperature"]),
                         ("weather_code", code), ("precipitation_probability", pop), ("is_day", int(is_day))):
                hourly[k].append(v)
        d = days.setdefault(t.date().isoformat(), {"t": [], "codes": [], "pop": [], "uv": []})
        d["t"].append(det["air_temperature"])
        if symbol:
            d["codes"].append((t.hour, code))
        if pop is not None:
            d["pop"].append(pop)
        if det.get("ultraviolet_index_clear_sky") is not None:
            d["uv"].append(det["ultraviolet_index_clear_sky"])
    first = series[0]
    det = first["data"]["instant"]["details"]
    symbol = ((first["data"].get("next_1_hours") or {}).get("summary") or {}).get("symbol_code", "cloudy")
    code, is_day = yr_code(symbol)
    daily = _pick_daily(days)
    try:  # восход и закат — тоже у MET Norway; не ответили — просто без них
        offset = datetime.now().astimezone().strftime("%z")
        req = urllib.request.Request("https://api.met.no/weatherapi/sunrise/3.0/sun?" + urllib.parse.urlencode(
            {"lat": f"{lat:.4f}", "lon": f"{lon:.4f}", "date": date.today().isoformat(),
             "offset": offset[:3] + ":" + offset[3:]}), headers={"User-Agent": METNO_AGENT})
        with urllib.request.urlopen(req, timeout=10) as r:
            sun = json.load(r)["properties"]
        daily["sunrise"] = [sun["sunrise"]["time"][:16]]
        daily["sunset"] = [sun["sunset"]["time"][:16]]
    except Exception as _err:
        applog.error("weather.fetch_metno", _err)
    return {"current": {"temperature_2m": det["air_temperature"], "weather_code": code,
                        "wind_speed_10m": det.get("wind_speed", 0), "relative_humidity_2m": round(det["relative_humidity"])
                        if det.get("relative_humidity") is not None else None, "is_day": int(is_day),
                        "pressure_msl": det.get("air_pressure_at_sea_level"),
                        "wind_direction_10m": det.get("wind_from_direction"),
                        "wind_gusts_10m": det.get("wind_speed_of_gust")},
            "hourly": hourly, "daily": daily, "fixed": {"text": CODES.get(code, ""), "source": "MET Norway (yr.no)"}}


def owm_code(i):
    """Код погоды OpenWeatherMap -> код WMO (для наших значков)."""
    if 200 <= i < 300:
        return 95
    if 300 <= i < 400:
        return 53
    if i in (500, 501, 502):
        return {500: 61, 501: 63, 502: 65}[i]
    if 503 <= i <= 504:
        return 65
    if i == 511 or 611 <= i <= 616:
        return 66
    if 520 <= i < 600:
        return 80
    if i in (600, 601, 602):
        return {600: 71, 601: 73, 602: 75}[i]
    if 620 <= i < 700:
        return 85
    if 700 <= i < 800:
        return 45
    return {800: 0, 801: 1, 802: 2}.get(i, 3)


def fetch_owm(lat, lon, key):
    """OpenWeatherMap по твоему ключу (бесплатные «сейчас» и прогноз по 3 часа на 5 дней)."""
    def get(name):
        url = f"https://api.openweathermap.org/data/2.5/{name}?" + urllib.parse.urlencode(
            {"lat": lat, "lon": lon, "appid": key, "units": "metric", "lang": {"en": "en", "uk": "ua", "es": "es"}.get(LANG, "ru")})
        with urllib.request.urlopen(url, timeout=10) as r:
            return json.load(r)
    cur, fc = get("weather"), get("forecast")
    tz = timezone(timedelta(seconds=cur.get("timezone", 0)))  # время места, а не компьютера
    local = lambda ts: datetime.fromtimestamp(ts, tz)  # noqa: E731
    w = cur["weather"][0]
    hourly = {"time": [], "temperature_2m": [], "weather_code": [], "precipitation_probability": [], "is_day": []}
    days = {}
    items = fc.get("list", [])
    for n, it in enumerate(items):
        t = local(it["dt"])
        code = owm_code(it["weather"][0]["id"])
        pop = round(it.get("pop", 0) * 100)
        nxt = items[n + 1]["main"]["temp"] if n + 1 < len(items) else it["main"]["temp"]
        for h in range(3):  # прогноз по 3 часа — по часам, температура плавно к следующей точке
            hourly["time"].append((t + timedelta(hours=h)).strftime("%Y-%m-%dT%H:00"))
            hourly["temperature_2m"].append(it["main"]["temp"] + (nxt - it["main"]["temp"]) * h / 3)
            hourly["weather_code"].append(code)
            hourly["precipitation_probability"].append(pop)
            hourly["is_day"].append(int(it.get("sys", {}).get("pod", "d") == "d"))
        d = days.setdefault(t.date().isoformat(), {"t": [], "codes": [], "pop": [], "uv": []})
        d["t"] += [it["main"]["temp_max"], it["main"]["temp_min"]]
        d["codes"].append((t.hour, code))
        d["pop"].append(pop)
    today = local(cur["dt"]).date().isoformat()
    days.setdefault(today, {"t": [], "codes": [], "pop": [], "uv": []})
    days[today]["t"].append(cur["main"]["temp"])
    daily = _pick_daily(days)
    if "sunrise" in cur.get("sys", {}):
        daily["sunrise"] = [local(cur["sys"]["sunrise"]).strftime("%Y-%m-%dT%H:%M")]
        daily["sunset"] = [local(cur["sys"]["sunset"]).strftime("%Y-%m-%dT%H:%M")]
    m = cur["main"]
    return {"current": {"temperature_2m": m["temp"], "weather_code": owm_code(w["id"]),
                        "wind_speed_10m": cur.get("wind", {}).get("speed", 0), "relative_humidity_2m": m.get("humidity"),
                        "is_day": int(w.get("icon", "d").endswith("d")), "pressure_msl": m.get("sea_level", m.get("pressure")),
                        "wind_direction_10m": cur.get("wind", {}).get("deg"), "wind_gusts_10m": cur.get("wind", {}).get("gust")},
            "hourly": hourly, "daily": daily,
            "fixed": {"text": w.get("description", ""), "feels": m.get("feels_like"),
                      "visibility": cur["visibility"] / 1000 if cur.get("visibility") is not None else None,
                      "source": "OpenWeatherMap"}}


def find_places(query):
    """Места с таким названием — с областью, чтобы выбрать своё (одинаковых названий бывает много)."""
    found = get_json("https://geocoding-api.open-meteo.com/v1/search", name=query, count=10,
                     language=LANG).get("results") or []
    out = []
    for f in found:
        region = ", ".join(x for x in (f.get("admin1"), f.get("admin2"), f.get("country")) if x)
        out.append({"city": f["name"], "lat": f["latitude"], "lon": f["longitude"], "region": region})
    return out


def set_place(p):
    """Запомнить место для всех погодных виджетов (Погода, Метеочасы, Солнце)."""
    w = config.section("weather")
    w.update({"city": p["city"], "lat": p["lat"], "lon": p["lon"]})
    config.save()


def fetch(place):
    """Погода для места (в фоновом потоке). place — настройки «Погоды»: точные lat/lon, если место выбрано
    из списка, иначе только city (ищем по названию). -> данные или {"error": ...}."""
    try:
        if "lat" in place:
            name, lat, lon = place.get("city", ""), place["lat"], place["lon"]
        else:
            found = find_places(place.get("city", tr("Москва")))
            if not found:
                return {"error": tr("город не найден")}
            name, lat, lon = found[0]["city"], found[0]["lat"], found[0]["lon"]
        cfg = config.section("weather")
        source = current_source(cfg)
        sites = {"yandex": lambda: fetch_yandex(lat, lon, cfg["yandex_key"]), "metno": lambda: fetch_metno(lat, lon),
                 "owm": lambda: fetch_owm(lat, lon, cfg["owm_key"]), "openmeteo": lambda: fetch_openmeteo(lat, lon, source)}
        # выбранный сайт, не ответил — Open-Meteo, не ответил и он (у него бывает просроченный сертификат и обрывы) —
        # yr.no без ключа; под погодой пишем, кто не ответил
        chain = ([source] if source in sites and source != "openmeteo" else []) + ["openmeteo"]
        if source != "metno":
            chain.append("metno")
        note, last = "", None
        for site in chain:
            try:
                data = sites[site]()
            except Exception as ex:
                applog.error(f"погода: источник {site} не ответил", ex)
                last = ex
                label = SOURCES[source] if site == source else ("Open-Meteo" if site == "openmeteo" else SOURCES[site])
                code = getattr(ex, "code", None)
                if code in (401, 403):  # сервер ответил, но ключ не подошёл (неверный, ещё не включён, кончился)
                    note += tr("{} не принял ключ — ").format(label)
                else:
                    note += tr("{} не ответил ({}) — ").format(label, code or type(ex).__name__)
                continue
            data["name"] = name
            data["note"] = note
            if note and data.get("fixed"):
                data["fixed"]["source"] = note + data["fixed"]["source"]
            return data
        raise last
    except Exception as ex:  # нет сети и т.п.
        applog.error("weather.fetch", ex)
        return {"error": tr("нет связи ({})").format(type(ex).__name__)}


def fetch_openmeteo(lat, lon, source):
    """Open-Meteo (модель) и поправка по ближайшей метеостанции, если она не совсем рядом."""
    data = get_json("https://api.open-meteo.com/v1/forecast", latitude=lat, longitude=lon,
                    current="temperature_2m,weather_code,wind_speed_10m,relative_humidity_2m,is_day,"
                            "apparent_temperature,pressure_msl,wind_direction_10m,wind_gusts_10m",
                    hourly="temperature_2m,weather_code,precipitation_probability,is_day",
                    daily="weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,"
                          "precipitation_probability_max",
                    wind_speed_unit="ms", timezone="auto", forecast_days=4)
    try:  # станция — только уточнение: не ответила — погода всё равно есть
        st = fetch_station(lat, lon) if source != "model" else None
        if st and st["km"] > 5:
            # сколько модель ошибается на станции прямо сейчас — на столько поправим и у тебя
            at = get_json("https://api.open-meteo.com/v1/forecast", latitude=st["lat"], longitude=st["lon"],
                          elevation=st["elev"], current="temperature_2m")
            st["bias"] = st["temp"] - at["current"]["temperature_2m"]
    except Exception as _err:
        applog.error("weather.fetch_openmeteo", _err)
        st = None
    data["station"] = st
    return data


ALERT = os.path.join(ROOT, "weather_alert.json")  # для динамического острова: «через 40 мин дождь»


def precip_kind(code):
    """Осадки по коду WMO: 'rain' / 'snow' / 'storm' или None (сухо; туман — тоже сухо)."""
    if code is None or code < 51:
        return None
    if 95 <= code <= 99:
        return "storm"
    if 71 <= code <= 77 or code in (85, 86):
        return "snow"
    return "rain"


def weather_alert(data, now=None):
    """Резкая смена на ближайшие 3 часа: сухо -> осадки («start») или осадки -> сухо («stop»).
    -> {"key", "event", "kind", "at" (ЧЧ:ММ), "minutes", "temp", "updated"} или None. Почасовой прогноз — точность
    до часа; вероятность меньше 50% — не повод дёргать остров."""
    h = data.get("hourly") or {}
    times, codes = h.get("time") or [], h.get("weather_code") or []
    pops = h.get("precipitation_probability") or [None] * len(times)
    now = now or datetime.now()
    stamp = now.strftime("%Y-%m-%dT%H:00")
    if stamp not in times:
        return None
    i = times.index(stamp)
    cur = now_values(data)
    wet_now = precip_kind(cur["code"])
    for j in range(i + 1, min(i + 4, len(times))):
        kind = precip_kind(codes[j])
        sure = pops[j] is None or pops[j] >= 50
        at = datetime.fromisoformat(times[j])
        if not wet_now and kind and sure:
            event = "start"
        elif wet_now and not kind:
            event, kind = "stop", wet_now
        else:
            continue
        return {"key": f"{event}-{kind}-{times[j]}", "event": event, "kind": kind, "at": at.strftime("%H:%M"),
                "minutes": max(0, round((at - now).total_seconds() / 60)), "temp": round(cur["temp"]),
                "updated": time.time()}
    return None


NOW_FILE = os.path.join(ROOT, "weather_now.json")  # для острова: погода, когда на нём ничего нет


def save_now(data, now):
    """Сводка для острова: сейчас, мин/макс сегодня, следующие 5 часов. Остров берёт её, пока ей меньше 2 часов."""
    d, h = data.get("daily") or {}, data.get("hourly") or {}
    bias = (data.get("station") or {}).get("bias", 0.0) if "fixed" not in data else 0.0
    cur = data.get("current") or {}
    feels = (data.get("fixed") or {}).get("feels")
    if feels is None and cur.get("apparent_temperature") is not None:
        feels = cur["apparent_temperature"] + bias
    hours = []
    times = h.get("time") or []
    now_key = datetime.now().strftime("%Y-%m-%dT%H:00")
    start = next((i for i, t in enumerate(times) if t >= now_key), None)
    if start is not None:
        pops = h.get("precipitation_probability") or [None] * len(times)
        days = h.get("is_day") or [1] * len(times)
        for i in range(start + 1, min(start + 6, len(times))):
            hours.append({"t": times[i][11:16], "code": h["weather_code"][i], "day": days[i],
                          "temp": round(h["temperature_2m"][i] + bias), "pop": pops[i]})

    def first(name):
        v = d.get(name)
        return v[0] if v else None
    snap = {"updated": time.time(), "city": data.get("name", ""), "lat": data.get("latitude"),
            "lon": data.get("longitude"), "temp": round(now["temp"]), "code": now["code"],
            "is_day": now.get("is_day", 1), "text": now["text"], "feels": None if feels is None else round(feels),
            "hi": None if first("temperature_2m_max") is None else round(first("temperature_2m_max")),
            "lo": None if first("temperature_2m_min") is None else round(first("temperature_2m_min")),
            "rain": first("precipitation_probability_max"), "wind": round(now["wind"]), "hours": hours}
    try:
        tmp = NOW_FILE + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(snap, f, ensure_ascii=False)
        os.replace(tmp, NOW_FILE)
    except OSError:
        pass


def save_alert(alert):
    try:
        tmp = ALERT + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(alert or {}, f, ensure_ascii=False)
        os.replace(tmp, ALERT)
    except OSError:
        pass


class WeatherWidget(DesktopWidget):
    key = "weather"
    title = tr("Погода")
    description = tr("Сейчас и на 3 дня (нужен интернет)")
    loaded = Signal(object)

    def __init__(self, **kw):
        super().__init__(**kw)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(18, 14, 18, 14)
        self.set_head_chip(tr("загрузка"), kit.GRAY)  # плашка в шапке, как у остальных виджетов
        self.city = QLabel()
        self.city.setFixedHeight(22)
        self.city.setStyleSheet("font-size: 16px; font-weight: 600;")
        lay.addWidget(self.city)
        now = QHBoxLayout()
        self.icon = QLabel()
        self.icon.setFixedSize(46, 46)
        self.temp = QLabel()
        self.temp.setStyleSheet("font-size: 36px; font-weight: 300;")
        now.addWidget(self.icon)
        now.addWidget(self.temp)
        now.addStretch()
        # справа от температуры: что за погода и солнце (раньше — отдельной строкой ниже)
        side = QVBoxLayout()
        side.setSpacing(0)
        self.info = QLabel(tr("загрузка…"), alignment=Qt.AlignRight)
        self.info.setStyleSheet("font-size: 13px; font-weight: 600;")
        self.sun = QLabel(objectName="dim", alignment=Qt.AlignRight)
        self.sun.setStyleSheet("font-size: 11px;")
        side.addStretch()
        side.addWidget(self.info)
        side.addWidget(self.sun)
        side.addStretch()
        now.addLayout(side)
        lay.addLayout(now)
        # подробности: две строки по три (подпись мелко, значение крупнее)
        self.stats = QGridLayout()
        self.stats.setContentsMargins(0, 2, 0, 0)
        self.stats.setHorizontalSpacing(10)
        self.stats.setVerticalSpacing(4)
        lay.addLayout(self.stats)
        # по часам на ближайшие 12 часов (каждые 2 часа)
        self.hours = QHBoxLayout()
        self.hours.setContentsMargins(0, 6, 0, 0)
        lay.addLayout(self.hours)
        self.days = QHBoxLayout()
        lay.addLayout(self.days)
        self.source = QLabel(objectName="dim")  # откуда «сейчас»: Яндекс, станция или модель (одна строка)
        self.source.setStyleSheet("font-size: 10px;")
        lay.addWidget(self.source)
        # лишняя высота до целых ячеек — между «сейчас» и прогнозом: прогноз и подпись прижаты к низу
        lay.insertStretch(lay.indexOf(self.source) - 1)
        self.fit_grid(2)  # 2 ячейки в ширину, высота — целыми ячейками

        if not valid_key(config.section("weather").get("yandex_key")) and config.section("weather").get("yandex_key"):
            config.section("weather").pop("yandex_key")  # вместо ключа был вставлен текст — убрать, мешает
            config.save()
        self.loaded.connect(self.show_data)
        # станции присылают сводку раз в 30 мин — смотрим каждые 15, чтобы не отставать
        self.timer = QTimer(self, interval=15 * 60 * 1000, timeout=self.refresh)
        self.timer.start()
        self.refresh()

    def double_click(self):
        """Открыть погоду на сайте, откуда она сейчас (у Open-Meteo своей страницы нет — поиск «погода город»)."""
        lat, lon = self.cfg.get("lat"), self.cfg.get("lon")
        source = current_source(self.cfg)
        if lat is not None and source == "metno":
            open_uri(f"https://www.yr.no/en/forecast/daily-table/{lat:.4f},{lon:.4f}")
        elif lat is not None and source == "yandex":
            open_uri(f"https://yandex.ru/pogoda/?lat={lat:.4f}&lon={lon:.4f}")
        elif lat is not None and source == "owm":
            open_uri(f"https://openweathermap.org/weathermap?basemap=map&cities=true&layer=temperature&lat={lat:.4f}&lon={lon:.4f}&zoom=10")
        else:
            city = urllib.parse.quote(self.cfg.get("city", tr("Москва")))
            open_uri(f"https://www.google.com/search?q={urllib.parse.quote(tr('погода'))}+{city}")  # «погода город»

    KEY_HELP = {
        "yandex": tr("Ключ API Яндекс Погоды (берётся в кабинете разработчика:\n"
                     "yandex.ru/pogoda/b2b/console). Пусто — убрать ключ."),
        "owm": tr("Ключ API OpenWeatherMap (бесплатный: home.openweathermap.org/api_keys;\n"
                  "новый ключ начинает работать не сразу, бывает до пары часов). Пусто — убрать ключ."),
    }

    def ask_key(self, source):
        """Свой ключ сайта погоды: вставляешь сам; хранится только в config.json. -> есть ли теперь ключ."""
        field = KEYS[source]
        key, ok = QInputDialog.getText(None, SOURCES[source], self.KEY_HELP[source], QLineEdit.Password,
                                       self.cfg.get(field, ""))
        if not ok:
            return valid_key(self.cfg.get(field))
        key = key.strip()
        if key and not valid_key(key):
            QMessageBox.information(None, SOURCES[source], tr("Это не похоже на ключ: ключ — одна строка без пробелов.\n"
                                    "Скопируй сам ключ из кабинета, а не пример кода."))
            return valid_key(self.cfg.get(field))
        if key:
            self.cfg[field] = key
        else:
            self.cfg.pop(field, None)
            if self.cfg.get("source") == source:  # ключ убрали — и сайт этот больше не выбран
                self.cfg["source"] = "auto"
        config.save()
        self.refresh_all()
        return bool(key)

    def set_source(self, source):
        """Выбрать сайт погоды (для Погоды и Метеочасов). Сайту нужен ключ, а его нет — сначала спросить."""
        if source in KEYS and not valid_key(self.cfg.get(KEYS[source])) and not self.ask_key(source):
            return
        self.cfg["source"] = source
        config.save()
        self.info.setText(tr("загрузка…"))
        self.refresh_all()

    def refresh_all(self):
        for w in activity.widgets():  # Погода, Метеочасы, Солнце, Воздух — сразу по-новому
            for name in ("refresh", "refresh_weather"):
                if w.key in ("weather", "meteoclock", "sun", "air") and hasattr(w, name):
                    getattr(w, name)()

    def add_actions(self, menu):
        menu.addAction(tr("Город или село…"), self.ask_city)
        sub = menu.addMenu(tr("Откуда погода"))
        now = current_source(self.cfg)
        for name, label in SOURCES.items():
            text = label + (tr(" (свой ключ)") if name in KEYS else "")
            a = sub.addAction(text, lambda n=name: self.set_source(n))
            a.setCheckable(True)
            a.setChecked(name == now)
        sub.addSeparator()
        for name in KEYS:
            sub.addAction(tr("Ключ: {}…").format(SOURCES[name]), lambda n=name: self.ask_key(n))
        menu.addAction(tr("Обновить"), self.refresh)

    def ask_city(self):
        """Название -> список мест с областями -> выбрать своё; запоминаются точные координаты."""
        text, ok = QInputDialog.getText(None, tr("Погода"), tr("Город или село:"), text=self.cfg.get("city", tr("Москва")))
        if not ok or not text.strip():
            return
        try:
            places = find_places(text.strip())
        except Exception as _err:
            applog.error("weather.WeatherWidget.ask_city", _err)
            places = []
        if not places:
            QMessageBox.information(None, tr("Погода"), tr("Не нашёл такого места. Попробуй по-другому или латиницей."))
            return
        labels = [f"{p['city']} — {p['region']}" for p in places]
        choice, ok = QInputDialog.getItem(None, tr("Погода"), tr("Какое именно?"), labels, 0, False)
        if ok:
            set_place(places[labels.index(choice)])
            self.refresh_all()

    def set_city(self, text):
        """Название места — в одну строку с многоточием (длинное «Санкт-Петербург, Ленинградская область» уходило
        за край карточки, проверка 26.11.2026); целиком — в подсказке."""
        f = QFont(self.city.font())
        f.setPixelSize(16)
        f.setWeight(QFont.DemiBold)
        width = max(40, self.card().width() - 36 - chip_width(self.head_chip[0]) - 6)
        self.city.setToolTip(text)
        self.city.setText(QFontMetricsF(f).elidedText(text, Qt.ElideRight, width))

    def refresh(self):
        self.set_city(self.cfg.get("city", tr("Москва")))
        threading.Thread(target=self._fetch_and_show, args=(dict(self.cfg),), daemon=True).start()

    def _retry(self):
        self.retry_soon = False
        self.refresh()

    def _fetch_and_show(self, place):
        data = fetch(place)
        try:
            self.loaded.emit(data)
        except RuntimeError:  # виджет уже закрыли, пока грузилось
            pass

    def show_data(self, data):
        if "error" in data:
            self.info.setText(data["error"])
            self.set_head_chip(tr("нет сети"), kit.RED)
            # сеть не ответила (часто сразу после запуска Windows) — не ждать 15 минут до следующего раза
            if not getattr(self, "retry_soon", False):
                self.retry_soon = True
                QTimer.singleShot(60 * 1000, self._retry)
            return
        now = now_values(data)
        try:
            save_alert(weather_alert(data))
        except (KeyError, TypeError, ValueError):
            pass
        try:
            save_now(data, now)
        except (KeyError, TypeError, ValueError, IndexError):
            pass
        self.set_head_chip(tr("сейчас"), kit.GREEN)
        self.set_city(data["name"])
        self.icon.setPixmap(icons.pixmap(icons.weather_kind(now["code"], now["is_day"]), 52))
        self.temp.setText(f"{now['temp']:+.0f}°")
        self.info.setText(now["text"].capitalize())
        d0 = data.get("daily", {})
        sunrise, sunset = (d0.get("sunrise") or [""])[0], (d0.get("sunset") or [""])[0]
        self.sun.setText(tr("восход {} · закат {}").format(sunrise[11:16], sunset[11:16]) if sunrise and sunset else "")
        fm = self.source.fontMetrics()
        self.source.setToolTip(now["source"])  # полностью — по наведению
        self.source.setText(fm.elidedText(now["source"], Qt.ElideRight, self.card().width() - 36))
        self.show_stats(data, now)
        self.show_hours(data)

        while self.days.count():
            old = self.days.takeAt(0).widget()
            old.hide()  # сразу: иначе до deleteLater старые дни рисуются под новыми (как было у «Дел»)
            old.setParent(None)
            old.deleteLater()
        d = data["daily"]
        for i in range(1, len(d["time"])):
            day = QWidget()
            col = QVBoxLayout(day)
            col.setContentsMargins(0, 2, 0, 0)
            col.setSpacing(1)
            name = QLabel(DAYS[date.fromisoformat(d["time"][i]).weekday()], objectName="dim",
                          alignment=Qt.AlignCenter)
            pic = QLabel(alignment=Qt.AlignCenter)
            pic.setPixmap(icons.pixmap(icons.weather_kind(d["weather_code"][i]), 24))
            temps = QLabel(f"{d['temperature_2m_max'][i]:+.0f}° / {d['temperature_2m_min'][i]:+.0f}°",
                           objectName="dim", alignment=Qt.AlignCenter)
            for lbl in (name, temps):
                lbl.setStyleSheet("font-size: 12px;")
            col.addWidget(name)
            col.addWidget(pic)
            col.addWidget(temps)
            self.days.addWidget(day)
        self.adjustSize()

    @staticmethod
    def _clear(lay):
        while lay.count():
            w = lay.takeAt(0).widget()  # один раз: после setParent(None) item.widget() уже None (падало)
            if w is not None:
                w.hide()
                w.setParent(None)
                w.deleteLater()

    def show_stats(self, data, now):
        """Подробности: ощущается, давление, ветер (откуда и порывы), осадки сегодня, УФ, восход и закат."""
        self._clear(self.stats)
        cur, d = data.get("current", {}), data.get("daily", {})
        bias = (data.get("station") or {}).get("bias", 0.0) if "fixed" not in data else 0.0
        feels = (data.get("fixed") or {}).get("feels")
        if feels is None and cur.get("apparent_temperature") is not None:
            feels = cur["apparent_temperature"] + bias
        cells = []
        if feels is not None:
            cells.append((tr("ощущается"), f"{feels:+.0f}°"))
        if cur.get("pressure_msl") is not None:
            cells.append((tr("давление"), tr("{:.0f} мм").format(cur['pressure_msl'] * 0.750062)))
        wind = tr("штиль") if now["wind"] < 0.5 else tr("{:.0f} м/с").format(now['wind'])
        if now["wind"] >= 0.5 and cur.get("wind_direction_10m") is not None:
            wind = WIND[int((cur["wind_direction_10m"] + 22.5) // 45) % 8] + " " + wind
        if cur.get("wind_gusts_10m") and cur["wind_gusts_10m"] >= now["wind"] + 2:
            wind += tr(", до {:.0f}").format(cur['wind_gusts_10m'])
        cells.append((tr("ветер"), wind))

        def today(name):
            v = d.get(name)
            return v[0] if v else None
        if today("precipitation_probability_max") is not None:
            cells.append((tr("осадки"), f"{today('precipitation_probability_max'):.0f}%"))
        if today("uv_index_max") is not None:
            uv = today("uv_index_max")
            cells.append((tr("УФ"), f"{uv:.0f} · " + (tr("низкий") if uv < 3 else tr("средний") if uv < 6 else tr("высокий"))))
        if now["visibility"] is not None and now["visibility"] < 8:
            cells.insert(0, (tr("видимость"), tr("{:.0f} км").format(now['visibility'])))
        if now["humidity"] is not None:
            cells.insert(3, (tr("влажность"), f"{now['humidity']}%"))
        for i, (label, value) in enumerate(cells[:6]):
            box = QWidget()
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            col.setSpacing(0)
            top = QLabel(label, objectName="dim")
            top.setStyleSheet("font-size: 10px;")
            val = QLabel(value)
            val.setStyleSheet("font-size: 13px; font-weight: 600;")
            col.addWidget(top)
            col.addWidget(val)
            self.stats.addWidget(box, i // 3, i % 3)

    def show_hours(self, data):
        """По часам: 6 точек через 2 часа от текущего часа — время, значок, температура, вероятность осадков."""
        self._clear(self.hours)
        h = data.get("hourly")
        if not h or not h.get("time"):
            return
        now_key = datetime.now().strftime("%Y-%m-%dT%H:00")
        start = next((i for i, t in enumerate(h["time"]) if t >= now_key), 0)
        bias = (data.get("station") or {}).get("bias", 0.0)
        for k in range(6):
            i = start + 2 + 2 * k  # «сейчас» уже показано крупно — с ближайших часов
            if i >= len(h["time"]):
                break
            box = QWidget()
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            col.setSpacing(1)
            t = QLabel(h["time"][i][11:16], objectName="dim", alignment=Qt.AlignCenter)
            t.setStyleSheet("font-size: 10px;")
            pic = QLabel(alignment=Qt.AlignCenter)
            day = h.get("is_day", [1] * len(h["time"]))[i]
            pic.setPixmap(icons.pixmap(icons.weather_kind(h["weather_code"][i], day), 20))
            temp = QLabel(f"{h['temperature_2m'][i] + bias:+.0f}°", alignment=Qt.AlignCenter)
            temp.setStyleSheet("font-size: 12px; font-weight: 600;")
            col.addWidget(t)
            col.addWidget(pic)
            col.addWidget(temp)
            rain = (h.get("precipitation_probability") or [None] * len(h["time"]))[i]
            if rain:  # дождь вероятен — синим под температурой
                r = QLabel(f"{rain:.0f}%", alignment=Qt.AlignCenter)
                r.setStyleSheet("font-size: 10px; color: #5ab8ff;")
                col.addWidget(r)
            self.hours.addWidget(box)
