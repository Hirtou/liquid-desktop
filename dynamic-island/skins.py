# Liquid Desktop — © 2026 Hirtou (https://github.com/Hirtou) · MIT License
"""Темы оформления: оттенок стекла, кромка, свечение и цвет акцента — для всех виджетов сразу.

Тема хранится в config["app"]["skin"]. Цвета акцента — общие объекты QColor (ACCENT, ACCENT2): виджеты берут их
при импорте (BLUE = skins.ACCENT), а смена темы перекрашивает эти же объекты на месте — поэтому всё меняется
без перезапуска, достаточно перерисовать.

«Liquid» — как было до тем: стекло считается по настройкам «Размытие» и «Замутнение», синий акцент.
Тёмные темы (Ночь, Неон, Закат, Минимал) включают тёмное стекло на любых обоях.
Файл одинаковый у виджетов и острова (остров берёт id темы из config.json виджетов)."""
import colorsys
import os

import numpy as np
from PySide6.QtGui import QColor

from lang import tr


def _load_rust():
    """Rust-модуль стекла (liquid_glass.*.pyd) с функцией glow. Лежит у виджетов; остров ищет его в соседней
    папке виджетов. Нет модуля / старый без glow / LIQUID_NO_RUST=1 — свечение считает numpy, как раньше."""
    if os.environ.get("LIQUID_NO_RUST"):
        return None
    import importlib
    import sys
    here = os.path.dirname(os.path.abspath(__file__))
    for folder in (here, os.path.join(os.path.dirname(here), "виджеты"),
                   os.path.join(os.path.dirname(here), "desktop-widgets")):
        added = False
        try:
            if folder != here and folder not in sys.path and os.path.isdir(folder):
                sys.path.append(folder)
                added = True
            mod = importlib.import_module("liquid_glass")
            if hasattr(mod, "glow"):
                return mod
            return None
        except Exception:
            if added:
                sys.path.remove(folder)
    return None


_rust = _load_rust()

# id: название, подпись, оттенок стекла, размытие, замутнение, кромка (цвет, яркость 0..1, толщина),
#     свечение вокруг карточки, акцент, второй акцент (светлее, для градиентов колец), тёмное стекло
SKINS = {
    "liquid": dict(name="Liquid", sub=tr("прозрачное, чёткое"), tint=None, blur=None, haze=None, rim=None, glow=None,
                   accent="#2f6bff", accent2="#36c6ff", dark=None),
    "night": dict(name=tr("Ночь"), sub=tr("плотное, холодное"), tint=("#0b1020", 0.55), blur=6, haze=30,
                  rim=("#9ab8ff", 0.55, 1.0), glow=None, accent="#5fa8ff", accent2="#9fd0ff", dark=True),
    # неоновая трубка: тонкая яркая кромка и мягкий размытый ореол (не кольца), стекло тёмное, но не чёрное
    "neon": dict(name=tr("Неон"), sub=tr("светящаяся кромка"), tint=("#0d0820", 0.42), blur=4, haze=20,
                 rim=("grad", "#4fe8ff", "#d76bff", 0.9, 1.4), glow=("grad", "#38dcff", "#c45cff"),
                 accent="#38dcff", accent2="#c45cff", dark=True),
    "sunset": dict(name=tr("Закат"), sub=tr("тёплый градиент"), tint=("grad", "#ff7a3d", "#c2367a", 0.40),
                   blur=2, haze=-10, rim=("#ffc49a", 0.8, 1.0), glow=None, accent="#ff7f50", accent2="#ffc15c",
                   dark=True),
    "sakura": dict(name=tr("Сакура"), sub=tr("розовый оттенок"), tint=("#ff8fb8", 0.30), blur=2, haze=-20,
                   rim=("#ffd0e2", 0.8, 1.0), glow=None, accent="#ff5f9a", accent2="#ffa3c4", dark=None),
    "forest": dict(name=tr("Лес"), sub=tr("зелёное, матовое"), tint=("#2f6b3a", 0.38), blur=5, haze=10,
                   rim=("#bff5c8", 0.6, 1.0), glow=None, accent="#3fcf7f", accent2="#9df0b8", dark=None),
    "minimal": dict(name=tr("Минимал"), sub=tr("без размытия, плоское"), tint=("#1c1c20", 0.86), blur=0, haze=0,
                    rim=("#ffffff", 0.18, 1.0), glow=None, accent="#8c8c96", accent2="#c4c4cc", dark=True),
    # как папки на рабочем столе телефона (ColorOS 17, замеры с OnePlus 15 07.12.2026): сильно размыто, цвета обоев
    # сочные (тёплый свет просвечивает пятнами), без затемнения, сверху светлая вуаль ~12–14% белого;
    # кромка со светом сверху: у верха ~39% белого, к середине тает, низ почти не виден (окантовка папок лаунчера).
    # Первая версия («Акрил»: тёмная #18181c 0.30, радиус 3) от Liquid почти не отличалась — «есть вообще разница?»;
    # с радиусом 8 и тёмной заливкой была ровная серая плашка. Ключ "acrylic" оставлен — он в настройках у тех, кто выбрал
    "acrylic": dict(name=tr("Иней"), sub=tr("матовое, светлое"), tint=("#ffffff", 0.14), blur=5, haze=-50,
                    rim=("top", "#ffffff", 1.0, 1.0), glow=None, accent="#3d7cff", accent2="#6fb4ff", dark=True,
                    floor=(5, -50), light_tint=("#ffffff", 0.6)),
    # новогодняя (07.12.2026): тёмно-зелёное стекло, кромка золото → красный, акценты красный с золотом.
    # lights — гирлянда по краю карточки: огоньки четырёх цветов, чётные и нечётные перемигиваются (paint_lights)
    "xmas": dict(name=tr("Ёлка"), sub=tr("гирлянда по краю"), tint=("#0b3d22", 0.55), blur=4, haze=-10,
                 rim=("grad", "#ffd36b", "#d8323f", 0.85, 1.2), glow=None, accent="#e8384f", accent2="#ffc94d",
                 dark=True, lights=True),
    # вторая новогодняя (10.12.2026): ледяное тёмно-синее стекло, кромка белый → голубой, холодная гирлянда
    # (белые, голубые и сиреневые огоньки — как сосульки), со снегом по умолчанию (core.snow_on)
    "frost": dict(name=tr("Мороз"), sub=tr("ледяное, холодная гирлянда"), tint=("grad", "#1f5590", "#0a1a38", 0.50),
                  blur=5, haze=-20, rim=("grad", "#ffffff", "#7cc8ff", 0.9, 1.2), glow=None, accent="#4fb8ff",
                  accent2="#c8ecff", dark=True, lights=("#eaf7ff", "#6cc2ff", "#ffffff", "#a99bff")),
    "auto": dict(name=tr("Авто"), sub=tr("цвет из обоев"), tint=("auto", 0.40), blur=3, haze=0,
                 rim=("auto", 0.8, 1.0), glow=None, accent="auto", accent2="auto", dark=None),
    # своя тема: цвета берутся из config["app"]["custom_skin"] (см. CUSTOM_DEFAULT, set_custom)
    "custom": dict(name=tr("Кастомная"), sub=tr("свои цвета и свечение"), tint=("custom",), blur=None, haze=None,
                   rim=("custom",), glow=None, accent="custom", accent2="custom", dark=True),
}
ORDER = ["liquid", "acrylic", "xmas", "frost", "night", "neon", "sunset", "sakura", "forest", "minimal", "auto", "custom"]

# Своя тема. Цвет — "#RRGGBBAA" (как в CSS). Градиент: вид (linear/radial), угол (как в CSS: 0 — снизу вверх,
# 90 — слева направо) и точки [цвет, место 0..100].
# Свечение: horizontal — слева один цвет, справа другой; vertical — сверху и снизу; cross — 4 цвета
# (сверху, справа, снизу, слева).
CUSTOM_DEFAULT = dict(
    glow=True, layout="horizontal", glow_size=50,
    glow_colors=["#c8c8d2ff", "#8a8a96ff", "#c8c8d2ff", "#8a8a96ff"],
    fill=dict(kind="linear", angle=135, stops=[["#3a3a42d0", 0], ["#24242ad0", 100]]),
    rim=dict(kind="linear", angle=180, stops=[["#e6e6eeff", 0], ["#9a9aa6ff", 100]]),
    accent=dict(kind="linear", angle=90, stops=[["#8c8c96ff", 0], ["#c4c4ccff", 100]]),
)
_custom = None  # своя тема сейчас (словарь как CUSTOM_DEFAULT)
_glow_size = 50  # «Размер свечения» встроенной темы со свечением (у каждой свой, config app.glow_sizes; 50 — как было)


def glow_size_of(app, skin_id):
    """Размер свечения встроенной темы из настроек виджетов (раздел app) -> 0..100, по умолчанию 50."""
    sizes = app.get("glow_sizes") if isinstance(app, dict) else None
    v = sizes.get(skin_id, 50) if isinstance(sizes, dict) else 50
    return max(0, min(100, v)) if isinstance(v, int) and not isinstance(v, bool) else 50


def has_glow(skin_id=None):
    """У темы есть свечение вокруг карточки? (у своей — если включено в редакторе)"""
    sid = skin_id or _current
    if sid == "custom":
        return bool((_custom or custom_spec())["glow"])
    return bool(SKINS.get(sid, {}).get("glow"))
FILL_MAX = 0.42  # заливка своей темы сильнее не бывает: под ней должно оставаться живое стекло


def custom_spec(spec=None):
    """Своя тема с подставленными недостающими полями (старый или битый конфиг не роняет программу)."""
    import copy
    out = copy.deepcopy(CUSTOM_DEFAULT)
    if isinstance(spec, dict):
        for k in out:
            if k in spec and type(spec[k]) is type(out[k]):
                out[k] = copy.deepcopy(spec[k])
    if out["layout"] not in ("horizontal", "vertical", "cross"):
        out["layout"] = "horizontal"
    out["glow_size"] = max(0, min(100, out["glow_size"]))
    while len(out["glow_colors"]) < 4:
        out["glow_colors"].append("#ffffffff")
    for key in ("fill", "rim", "accent"):
        g = out[key]
        if g.get("kind") not in ("linear", "radial"):
            g["kind"] = "linear"
        try:
            g["angle"] = int(g.get("angle", 90)) % 360
            g["stops"] = sorted(([str(c), max(0, min(100, int(at)))] for c, at in g["stops"]), key=lambda s: s[1])
        except Exception:
            g.update(copy.deepcopy(CUSTOM_DEFAULT[key]))
        if not g["stops"]:
            g["stops"] = copy.deepcopy(CUSTOM_DEFAULT[key]["stops"])
        if len(g["stops"]) > 6:  # старый конфиг с сотней точек (спамили «+») — оставить 6 через равные шаги
            st = g["stops"]
            g["stops"] = [st[round(i * (len(st) - 1) / 5)] for i in range(6)]
    return out


def rgba(s):
    """"#RRGGBBAA" / "#RRGGBB" -> QColor (у Qt 8 знаков — это #AARRGGBB, поэтому разбираем сами)."""
    h = str(s).lstrip("#")
    try:
        if len(h) == 8:
            return QColor(int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), int(h[6:8], 16))
        if len(h) == 6:
            return QColor(int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))
    except ValueError:
        pass
    return QColor(255, 255, 255)


def hex_rgba(c):
    """QColor -> "#RRGGBBAA"."""
    return "#%02x%02x%02x%02x" % (c.red(), c.green(), c.blue(), c.alpha())


def _stops(g):
    return [(at / 100.0, rgba(c)) for c, at in sorted(g["stops"], key=lambda s: s[1])]


def qt_gradient(g, rect, alpha=1.0):
    """Градиент своей темы кистью Qt на прямоугольник rect (alpha — общий множитель прозрачности)."""
    import math
    from PySide6.QtCore import QPointF
    from PySide6.QtGui import QLinearGradient, QRadialGradient
    c = rect.center()
    if g["kind"] == "radial":
        q = QRadialGradient(c, max(1.0, math.hypot(rect.width(), rect.height()) / 2))
    else:
        a = math.radians(g["angle"])
        dx, dy = math.sin(a), -math.cos(a)
        half = (abs(rect.width() * dx) + abs(rect.height() * dy)) / 2
        q = QLinearGradient(QPointF(c.x() - dx * half, c.y() - dy * half), QPointF(c.x() + dx * half, c.y() + dy * half))
    for at, col in _stops(g):
        col.setAlpha(int(col.alpha() * alpha))
        q.setColorAt(at, col)
    return q


def gradient_array(g, w, h):
    """Градиент своей темы по пикселям: (h·w, 4) float32, RGBA 0..255 — для оттенка стекла."""
    import math
    xs = np.arange(w, dtype=np.float32)[None, :] + 0.5 - w / 2
    ys = np.arange(h, dtype=np.float32)[:, None] + 0.5 - h / 2
    if g["kind"] == "radial":
        t = np.sqrt(xs ** 2 + ys ** 2) / max(1.0, math.hypot(w, h) / 2)
    else:
        a = math.radians(g["angle"])
        dx, dy = math.sin(a), -math.cos(a)
        half = max(1e-3, (abs(w * dx) + abs(h * dy)) / 2)
        t = (xs * dx + ys * dy) / (2 * half) + 0.5
    t = np.clip(t, 0, 1).reshape(-1)
    st = _stops(g)
    at = np.array([s[0] for s in st], np.float32)
    out = np.empty((t.size, 4), np.float32)
    for i, ch in enumerate(("red", "green", "blue", "alpha")):
        out[:, i] = np.interp(t, at, np.array([getattr(s[1], ch)() for s in st], np.float32))
    return out


def glow_layout(force=False):
    """Раскладка свечения своей темы: (вид, [цвета]) или None — у остальных тем свечение сверху вниз.
    force — даже если сейчас включена другая тема (карточка своей темы в каталоге)."""
    c = _custom or custom_spec()
    if (_current != "custom" and not force) or not c["glow"]:
        return None
    return c["layout"], [rgba(x) for x in c["glow_colors"]]


def custom_dark(spec):
    """Своя тема тёмная, если заливка тёмная (иначе текст на светлой заливке — тёмный, как в светлых темах)."""
    st = _stops(spec["fill"])
    return sum(c.lightnessF() for _, c in st) / len(st) < 0.55

ACCENT = QColor("#2f6bff")    # общий акцент: кнопки, кольца, галочки, полоски
ACCENT2 = QColor("#36c6ff")   # светлая пара к акценту (второй конец градиента у колец)
version = 0                   # меняется при каждой смене темы — по нему виджеты сбрасывают свои кэши
_current = "liquid"
_auto = None                  # (оттенок стекла, акцент, акцент2) из обоев для темы «Авто»


def current():
    return SKINS[_current]


def current_id():
    return _current


def _hex(h):
    h = h.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32)


def _wallpaper_path():
    """Обои Windows (как glass._wallpaper_path — своя копия: этот файл общий у виджетов и острова)."""
    import ctypes
    buf = ctypes.create_unicode_buffer(520)
    ctypes.windll.user32.SystemParametersInfoW(0x73, 520, buf, 0)  # SPI_GETDESKWALLPAPER
    if buf.value and os.path.exists(buf.value):
        return buf.value
    cached = os.path.expandvars(r"%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper")
    return cached if os.path.exists(cached) else ""


_wall_cache = {}   # (путь, время изменения) -> результат: чтение и сжатие обоев ~80 мс, а зовут часто (превью)


def _from_wallpaper():
    """Средний цвет обоев -> насыщенный оттенок стекла и акцент того же тона. Живые обои не прочесть — None.
    Обои читаются один раз, пока файл не сменился."""
    path = _wallpaper_path()
    if not path:
        return None
    try:
        key = (path, os.path.getmtime(path))
    except OSError:
        return None
    if key not in _wall_cache:
        _wall_cache.clear()
        _wall_cache[key] = _read_wallpaper(path)
    return _wall_cache[key]


def _read_wallpaper(path):
    try:
        from PySide6.QtGui import QImage
        img = QImage(path)
        if img.isNull():
            return None
        img = img.scaled(64, 36).convertToFormat(QImage.Format_RGB888)
        a = np.frombuffer(img.constBits(), np.uint8).reshape(36, img.bytesPerLine())[:, :64 * 3].reshape(-1, 3)
        r, g, b = a.astype(np.float32).mean(axis=0) / 255
    except Exception:
        return None
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    tint = np.array(colorsys.hls_to_rgb(h, 0.30, min(1, s * 1.8 + 0.2)), np.float32) * 255
    acc = QColor.fromRgbF(*colorsys.hls_to_rgb(h, 0.58, 0.85))
    acc2 = QColor.fromRgbF(*colorsys.hls_to_rgb(h, 0.75, 0.9))
    return tint, acc, acc2


def apply(skin_id, custom=None, glow_size=50):
    """Включить тему: перекрасить общие цвета акцента. Виджеты после этого нужно перерисовать (см. main).
    custom — настройки своей темы (config["app"]["custom_skin"]); glow_size — размер свечения встроенной темы
    (glow_size_of: config["app"]["glow_sizes"]), у своей темы он свой, в custom."""
    global _current, version, _auto, _custom, _glow_size
    _current = skin_id if skin_id in SKINS else "liquid"
    _custom = custom_spec(custom)
    _glow_size = max(0, min(100, glow_size)) if isinstance(glow_size, int) and not isinstance(glow_size, bool) else 50
    _grad_cache.clear()
    s = SKINS[_current]
    s_custom = SKINS["custom"]
    s_custom["dark"] = True if custom_dark(_custom) else None
    s_custom["glow"] = ("grad", "#ffffff", "#ffffff") if _custom["glow"] else None
    if s["accent"] == "custom":
        st = _stops(_custom["accent"])
        acc, acc2 = st[0][1], st[-1][1]
    elif s["accent"] == "auto":
        _auto = _from_wallpaper()
        acc, acc2 = (_auto[1], _auto[2]) if _auto else (QColor("#2f6bff"), QColor("#36c6ff"))
    else:
        acc, acc2 = QColor(s["accent"]), QColor(s["accent2"])
    ACCENT.setRgb(acc.red(), acc.green(), acc.blue())
    ACCENT2.setRgb(acc2.red(), acc2.green(), acc2.blue())
    version += 1


def theme(cfg_theme):
    """Светлое/тёмное стекло с учётом темы: на «Авто» тёмные темы — тёмные, остальные — по обоям; если явно
    выбрано «Светлое» или «Тёмное» — оно и главнее темы. Раньше тёмная тема перебивала любой выбор, и
    переключатель «Тема» в «Стекле виджетов» ничего не менял («светлая и тёмная не меняется», 08.12.2026)."""
    if cfg_theme in ("light", "dark"):
        return cfg_theme
    return "dark" if current()["dark"] else cfg_theme


BLUR_DEFAULT, HAZE_DEFAULT, HAZE_MIN = 6, 50, -50  # ползунки «Размытие» / «Замутнение» по умолчанию (как в glass)


def glass_params(blur, haze):
    """Размытие и замутнение с учётом темы. У Liquid и своей темы — ровно из настроек. У остальных тем свой
    характер (Минимал плоский, Ночь плотная), но ползунки двигают и их: раньше тема подставляла свои числа,
    и «Размытие» / «Замутнение» в темах ничего не меняли. Сдвиг ползунка от значения по умолчанию
    прибавляется к числу темы."""
    s = current()
    blur = BLUR_DEFAULT if blur is None else blur
    haze = HAZE_DEFAULT if haze is None else haze
    if s["blur"] is not None:
        blur = max(0, min(10, s["blur"] + blur - BLUR_DEFAULT))
    if s["haze"] is not None:
        haze = max(HAZE_MIN, min(100, s["haze"] + haze - HAZE_DEFAULT))
    if s.get("floor"):
        # «Акрил» без размытия — уже не телефон: ползунки прибавляют, но ниже своего порога не опускают
        # (у кого «Размытие» на 0 для прозрачного Liquid, «Акрил» всё равно матовый)
        blur, haze = max(blur, s["floor"][0]), max(haze, s["floor"][1])
    return blur, haze


_grad_cache = {}


def tint_params(w, h, dark=True):
    """Оттенок темы для стекла w×h: (m, add) — rgb·m >> 6 + add; (-1, None) — без оттенка.
    add — int16: 3 числа или по пикселю (h*w*3, градиент «Заката»). Его же берёт Rust-модуль стекла.
    light_tint — свой оттенок светлого стекла: у «Инея» белый 0.14 над тёмным участком обоев пропускал синеву,
    и «Таймер» с «Делами» были не белые, а часы над снегом — белые («Дела и таймер не белые», 08.12.2026)."""
    t = current()["tint"]
    if not dark and current().get("light_tint"):
        t = current()["light_tint"]
    if not t:
        return -1, None
    if t[0] == "custom":
        g = _custom["fill"]
        key = (w, h, "custom", repr(g))
        hit = _grad_cache.get(key)
        if hit is None:
            # заливку своей темы поменяли (в редакторе — на каждое движение ползунка): прежние градиенты не нужны,
            # иначе копились до 64 штук по ~0.7 МБ
            for old in [k_ for k_ in _grad_cache if len(k_) == 4 and k_[2] == "custom" and k_[3] != key[3]]:
                del _grad_cache[old]
            arr = gradient_array(g, w, h)
            # непрозрачность 100% — самый сильный оттенок, но стекло всё равно просвечивает (FILL_MAX): со
            # сплошной заливкой акрил пропадал — карточки становились плоскими цветными плашками
            a = arr[:, 3:4] / 255 * FILL_MAX
            k = float(a.mean())
            hit = (k, (arr[:, :3] * a).astype(np.int16))
            if len(_grad_cache) > 64:
                _grad_cache.clear()
            _grad_cache[key] = hit
        k, add = hit
        return int(round((1 - k) * 64)), add
    if t[0] == "grad":
        k = t[3]
        key = (w, h, t[1], t[2], k)
        add = _grad_cache.get(key)
        if add is None:
            f = (np.linspace(0, 1, w, dtype=np.float32)[None, :] * 0.5 +
                 np.linspace(0, 1, h, dtype=np.float32)[:, None] * 0.5).reshape(-1, 1)
            add = ((_hex(t[1]) * (1 - f) + _hex(t[2]) * f) * k).astype(np.int16)
            if len(_grad_cache) > 64:
                _grad_cache.clear()
            _grad_cache[key] = add
    elif t[0] == "auto":
        if _auto is None:
            return -1, None
        k = t[1]
        add = (_auto[0] * k).astype(np.int16)
    else:
        k = t[1]
        add = (_hex(t[0]) * k).astype(np.int16)
    return int(round((1 - k) * 64)), add


def tint_rgb(rgb, w, h, dark=True):
    """Подмешать оттенок темы в стекло: rgb — (h*w, 3) int16 до прозрачности (из glass.render). На месте."""
    m, add = tint_params(w, h, dark)
    if m < 0:
        return
    # rgb·(1−k) + цвет·k целыми числами на месте: без временных массивов float64 (было +35% к стеклу).
    # (1−k) — в 64-х долях: 300·64 ещё влезает в int16
    np.multiply(rgb, m, out=rgb)
    np.right_shift(rgb, 6, out=rgb)
    np.add(rgb, add, out=rgb)


def _rim_spec(skin):
    """(цвет сверху, цвет снизу, яркость, толщина) кромки темы или None (кромка как была — белая)."""
    r = skin["rim"]
    if not r:
        return None
    if r[0] == "grad":
        return QColor(r[1]), QColor(r[2]), r[3], r[4]
    if r[0] == "top":
        return QColor(r[1]), QColor(r[1]), r[2], r[3]
    c = QColor(ACCENT).lighter(130) if r[0] == "auto" else QColor(r[0])
    return c, c, r[1], r[2]


def _mix(a, b):
    return QColor((a.red() + b.red()) // 2, (a.green() + b.green()) // 2, (a.blue() + b.blue()) // 2)


def rim_pen(rect, dark):
    """Кромка карточки / острова: (градиент сверху вниз, толщина). Одна функция для виджетов и острова."""
    from PySide6.QtGui import QLinearGradient
    if _current == "custom":
        return qt_gradient(_custom["rim"], rect, 0.75 if dark else 1.0), (1.4 if _custom["glow"] else 1.1)
    spec = _rim_spec(current())
    if current()["rim"] and current()["rim"][0] == "top":
        # свет сверху, как на телефоне: яркий верх, к середине тает, низ и бока почти не видны
        c, _, strength, width = spec
        g = QLinearGradient(rect.topLeft(), rect.bottomLeft())
        for at, alpha in ((0, 100), (0.12, 46), (0.5, 16), (1, 8)):
            col = QColor(c)
            col.setAlpha(min(255, int(alpha * strength)))
            g.setColorAt(at, col)
        return g, width
    top, bottom, strength, width = spec if spec else (QColor(255, 255, 255), QColor(255, 255, 255), 1.0, 1.0)
    a = (0.55 if dark else 1.0) * (1.6 if spec else 1.0) * strength
    g = QLinearGradient(rect.topLeft(), rect.bottomLeft())
    for at, base in ((0, 150), (0.5, 90 if spec else 45), (1, 130)):
        c = QColor(top) if at < 0.5 else QColor(bottom) if at > 0.5 else _mix(top, bottom)
        c.setAlpha(min(255, int(base * a)))
        g.setColorAt(at, c)
    return g, width


_BEVEL_CACHE = {}


def bevel(p, path, rect, dark, scale=1.0, cache=True):
    """Объём стекла, как у ColorOS 17 (шторка, экран блокировки): у края изнутри — мягкий свет, ярче
    в левом верхнем и правом нижнем углу, тише посередине сторон; середина ровная. Подходит для любой
    формы (карточка, капсула острова, кнопка): обводки формы с убывающей шириной, обрезанные по ней.
    scale — для мелочи (кнопки, переключатели) полоса света уже.
    От стекла кромка не зависит — рисуется один раз в картинку на форму/размер/тему и дальше копируется
    (26.11.2026: шесть обводок с градиентом на каждое новое стекло съедали ~1.2 мс на виджет за кадр).
    cache=False — для форм, которые меняются каждый кадр (капсула острова в анимации)."""
    from PySide6.QtCore import QPointF, QRectF, Qt
    from PySide6.QtGui import QImage, QPainter
    if not cache:
        _bevel_draw(p, path, rect, dark, scale)
        return
    res = p.device().devicePixelRatioF() * p.transform().m11()
    local = path.translated(-rect.topLeft())
    shape = tuple((round(e.x, 1), round(e.y, 1)) for e in (local.elementAt(i) for i in range(local.elementCount())))
    # без version: кромка от темы оформления не зависит (только форма, тёмная/светлая и масштаб). С version каждая
    # смена темы (а в редакторе своей темы — каждое движение ползунка) копила новые картинки — до 400 штук,
    # сотни МБ памяти (долгий прогон 27.11.2026)
    key = (shape, bool(dark), round(scale, 3), round(res, 3))
    img = _BEVEL_CACHE.get(key)
    if img is None:
        w, h = max(1, int(rect.width() * res + 2)), max(1, int(rect.height() * res + 2))
        img = QImage(w, h, QImage.Format_ARGB32_Premultiplied)
        img.fill(Qt.transparent)
        q = QPainter(img)
        q.setRenderHint(QPainter.Antialiasing)
        q.scale(res, res)
        _bevel_draw(q, local, QRectF(0, 0, rect.width(), rect.height()), dark, scale)
        q.end()
        if len(_BEVEL_CACHE) > 160:  # форм немного: карточки виджетов, кнопки, капсулы
            _BEVEL_CACHE.clear()
        _BEVEL_CACHE[key] = img
    p.save()
    p.setRenderHint(QPainter.SmoothPixmapTransform)
    p.drawImage(QRectF(rect.x(), rect.y(), img.width() / res, img.height() / res), img)
    p.restore()


def _bevel_draw(p, path, rect, dark, scale):
    from PySide6.QtCore import Qt
    from PySide6.QtGui import QLinearGradient, QPen
    p.save()
    p.setClipPath(path)
    p.setBrush(Qt.NoBrush)
    k = 0.6 if dark else 1.0
    # ширина обводки (наполовину внутри формы) и прибавка яркости: у края всё складывается — ярко,
    # дальше внутрь остаются только широкие слабые обводки — свет гаснет
    for width, a in ((17, 6), (13, 7), (9.5, 13), (6.5, 22), (3.8, 38), (1.8, 64)):
        g = QLinearGradient(rect.topLeft(), rect.bottomRight())
        g.setColorAt(0, QColor(255, 255, 255, int(a * k)))
        g.setColorAt(0.4, QColor(255, 255, 255, int(a * k * 0.2)))
        g.setColorAt(0.6, QColor(255, 255, 255, int(a * k * 0.2)))
        g.setColorAt(1, QColor(255, 255, 255, int(a * k * 0.75)))
        p.setPen(QPen(g, width * scale))
        p.drawPath(path)
    p.restore()


def glow_colors(skin=None):
    """Свечение вокруг карточки: (цвет сверху, цвет снизу) или None."""
    g = (skin or current())["glow"]
    if not g:
        return None
    if isinstance(g, tuple):
        return QColor(g[1]), QColor(g[2])
    return QColor(g), QColor(g)


def _soft(a, r):
    """Мягкое размытие маски (float32 H×W): три box-размытия по строкам и столбцам ≈ гаусс."""
    for _ in range(3):
        for axis in (0, 1):
            n = a.shape[axis]
            pad = [(0, 0), (0, 0)]
            pad[axis] = (r + 1, r)
            c = np.cumsum(np.pad(a, pad), axis=axis)
            hi = [slice(None)] * 2
            lo = [slice(None)] * 2
            hi[axis], lo[axis] = slice(2 * r + 1, 2 * r + 1 + n), slice(0, n)
            a = (c[tuple(hi)] - c[tuple(lo)]) / (2 * r + 1)
    return a


def glow_scale(spec=None):
    """«Размер свечения» (0..100, по умолчанию 50 — как было) -> (множитель ширины, множитель яркости).
    spec — своя тема из редактора (превью); без него — текущая тема: своя — её размер, встроенная — _glow_size."""
    if spec is None:
        if _current == "custom" and _custom is not None:
            spec = _custom
        else:
            spec = {"glow_size": _glow_size}
    s = max(0, min(100, spec.get("glow_size", 50) if isinstance(spec.get("glow_size", 50), int) else 50)) / 100
    # ширина ×0.4…×1.6: больше — ореол упирается в поле тени вокруг карточки (18 px) и обрезается краем окна
    return 0.4 + 1.2 * s, 0.6 + 0.8 * s


def glow_image(path, w, h, margin, top, bottom, strength=0.55, spread=7, res=1.0, layout=None, scale=None):
    """Ореол неоновой трубки вокруг формы path (координаты 0..w, 0..h): кромка формы, размытая в мягкое свечение,
    раскрашенное сверху вниз (top -> bottom), без самой формы внутри. Картинка (w+2·margin)×(h+2·margin),
    форма — со сдвигом margin. Считается в половинном размере (быстро, ореол всё равно мягкий)."""
    from PySide6.QtCore import QPointF, Qt
    from PySide6.QtGui import QImage, QPainter, QPen
    import math
    k = 0.5 * res
    sk, tk = scale or glow_scale()
    spread, strength = spread * sk, min(1.0, strength * tk)
    # размер картинки — целые пиксели, а масштаб — ровно под них (kx, ky): при масштабе экрана 125% округление
    # растягивало ореол при выводе, и он получался «не по размеру и кривой» (Диар)
    W, H = max(1, math.ceil((w + 2 * margin) * k)), max(1, math.ceil((h + 2 * margin) * k))
    kx, ky = W / (w + 2 * margin), H / (h + 2 * margin)
    mask = QImage(W, H, QImage.Format_Alpha8)
    mask.fill(0)
    p = QPainter(mask)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(kx, ky)
    p.translate(QPointF(margin, margin))
    p.setPen(QPen(Qt.white, 2.5))
    p.setBrush(Qt.NoBrush)
    p.drawPath(path)
    p.end()
    if _rust is not None:
        img = _glow_rust(path, mask, W, H, kx, ky, margin, top, bottom, strength, spread, k, layout)
        if img is not None:
            return img
    a = np.frombuffer(mask.constBits(), np.uint8).reshape(H, mask.bytesPerLine())[:, :W].astype(np.float32) / 255
    a = _soft(a, max(1, int(spread * k)))
    a = np.clip(a / max(float(a.max()), 1e-6), 0, 1) ** 0.8 * strength
    if margin > 0:  # к краю картинки (поле тени вокруг карточки) ореол сходит на нет: иначе широкий упирался
        # в край окна и обрезался ровной линией
        fw = max(1.0, margin * min(kx, ky) * 0.55)
        ex = np.minimum(np.arange(W, dtype=np.float32), np.arange(W, dtype=np.float32)[::-1]) + 0.5
        ey = np.minimum(np.arange(H, dtype=np.float32), np.arange(H, dtype=np.float32)[::-1]) + 0.5
        f = np.clip(np.minimum(ey[:, None], ex[None, :]) / fw, 0, 1)
        a *= f * f * (3 - 2 * f)
    # внутрь формы ореол не заходит: там стекло (иначе цвет ложится на текст)
    inside = QImage(W, H, QImage.Format_Alpha8)
    inside.fill(0)
    p = QPainter(inside)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(kx, ky)
    p.translate(QPointF(margin, margin))
    p.setPen(Qt.NoPen)
    p.setBrush(Qt.white)
    p.drawPath(path)
    p.end()
    ins = np.frombuffer(inside.constBits(), np.uint8).reshape(H, inside.bytesPerLine())[:, :W].astype(np.float32) / 255
    a *= 1 - ins
    lay = layout or glow_layout()
    if lay is None:
        t = np.linspace(0, 1, H, dtype=np.float32)[:, None]
        c0 = np.array([top.red(), top.green(), top.blue()], np.float32)
        c1 = np.array([bottom.red(), bottom.green(), bottom.blue()], np.float32)
        col = np.broadcast_to(c0 * (1 - t[..., None]) + c1 * t[..., None], (H, W, 3))  # H×1×3
    else:
        # раскладка — по самой форме, а не по картинке: у острова картинка во всё окно, а капсула — вверху,
        # и «сверху/снизу», «крест» считались от середины окна (капсула вся была «верхнего» цвета)
        br = path.boundingRect()
        box = ((br.left() + margin) * kx, (br.top() + margin) * ky, br.width() * kx, br.height() * ky)
        col, ca = _glow_paint(lay, W, H, box)
        a = a * ca
    out = np.empty((H, W, 4), np.uint8)
    out[..., :3] = col * a[..., None]  # premultiplied
    out[..., 3] = (a * 255).astype(np.uint8)
    img = QImage(out.data, W, H, W * 4, QImage.Format_RGBA8888_Premultiplied).copy()
    return img


def _inside_mask(path, W, H, kx, ky, margin):
    from PySide6.QtCore import QPointF, Qt
    from PySide6.QtGui import QImage, QPainter
    inside = QImage(W, H, QImage.Format_Alpha8)
    inside.fill(0)
    p = QPainter(inside)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(kx, ky)
    p.translate(QPointF(margin, margin))
    p.setPen(Qt.NoPen)
    p.setBrush(Qt.white)
    p.drawPath(path)
    p.end()
    return inside


def _glow_rust(path, mask, W, H, kx, ky, margin, top, bottom, strength, spread, k, layout):
    """То же, что numpy-ветка glow_image (числа совпадают до единицы яркости), но размытие, затухание и раскраска —
    в Rust, без GIL. Ошибка — None: досчитает numpy."""
    global _rust
    from PySide6.QtGui import QImage
    try:
        inside = _inside_mask(path, W, H, kx, ky, margin)
        m = np.frombuffer(mask.constBits(), np.uint8).reshape(H, mask.bytesPerLine())[:, :W]
        ins = np.frombuffer(inside.constBits(), np.uint8).reshape(H, inside.bytesPerLine())[:, :W]
        fw = max(1.0, margin * min(kx, ky) * 0.55) if margin > 0 else 0.0
        lay = layout or glow_layout()
        if lay is None:
            cols = np.array([[top.red(), top.green(), top.blue(), 1.0],
                             [bottom.red(), bottom.green(), bottom.blue(), 1.0]], np.float32)
            kind, box = 0, (0.0, 0.0, 1.0, 1.0)
        else:
            kind = {"horizontal": 1, "vertical": 2}.get(lay[0], 3)
            cols = np.array([[c.red(), c.green(), c.blue(), c.alpha() / 255] for c in lay[1]], np.float32)
            br = path.boundingRect()
            box = ((br.left() + margin) * kx, (br.top() + margin) * ky, max(br.width() * kx, 1.0),
                   max(br.height() * ky, 1.0))
        out = _rust.glow(np.ascontiguousarray(m), np.ascontiguousarray(ins), max(1, int(spread * k)), float(strength),
                         float(fw), kind, cols, *(float(v) for v in box))
        return QImage(out.data, W, H, W * 4, QImage.Format_RGBA8888_Premultiplied).copy()
    except Exception as err:
        _rust = None  # один раз сломалось — дальше numpy, без повторных ошибок на каждом кадре
        try:
            import applog
            applog.error("skins.glow (Rust)", err)
        except Exception:
            pass
        return None


def _smooth(x):
    """Пополам, но со стыком помягче: середина 30..70% — плавный переход."""
    x = np.clip((x - 0.3) / 0.4, 0, 1)
    return x * x * (3 - 2 * x)


def _glow_paint(lay, W, H, box=None):
    """Цвет свечения своей темы по пикселям: (H×W×3 RGB, H×W прозрачность 0..1).
    box — где форма на картинке (x, y, ш, в): стороны «слева/справа/сверху/снизу» — её, а не всей картинки."""
    kind, cols = lay
    arr = np.array([[c.red(), c.green(), c.blue(), c.alpha() / 255] for c in cols], np.float32)
    bx, by, bw, bh = box if box else (0, 0, W, H)
    bw, bh = max(bw, 1.0), max(bh, 1.0)
    fx = (np.arange(W, dtype=np.float32) + 0.5 - bx) / bw  # 0..1 поперёк формы (за краями — меньше 0 / больше 1)
    fy = (np.arange(H, dtype=np.float32) + 0.5 - by) / bh
    if kind in ("horizontal", "vertical"):
        if kind == "horizontal":  # слева первый цвет, справа второй
            t = _smooth(fx)[None, :, None]
        else:                     # сверху первый, снизу второй
            t = _smooth(fy)[:, None, None]
        c = arr[0] * (1 - t) + arr[1] * t
        c = np.broadcast_to(c, (H, W, 4))
    else:  # крест: сверху, справа, снизу, слева — по углу от центра формы
        ys = (fy * 2 - 1)[:, None]
        xs = (fx * 2 - 1)[None, :]
        ang = np.arctan2(ys, xs)  # 0 — справа, π/2 — снизу
        wts = []
        for base in (-np.pi / 2, 0.0, np.pi / 2, np.pi):  # сверху, справа, снизу, слева
            wts.append(np.maximum(0, np.cos(ang - base)) ** 3)
        wsum = sum(wts) + 1e-6
        c = sum(wt[..., None] * arr[i] for i, wt in enumerate(wts)) / wsum[..., None]
    return c[..., :3], c[..., 3]


def glow_pen(rect, top, bottom, alpha, width=2.0):
    """Перо одного кольца свечения: градиент сверху вниз с прозрачностью alpha (0..255)."""
    from PySide6.QtGui import QLinearGradient, QPen
    g = QLinearGradient(rect.topLeft(), rect.bottomLeft())
    for at, c in ((0, top), (1, bottom)):
        c = QColor(c)
        c.setAlpha(int(alpha))
        g.setColorAt(at, c)
    return QPen(g, width)


def tint_brush(rect):
    """Оттенок темы кистью Qt (для острова и превью): (кисть, сила 0..1) или None."""
    from PySide6.QtGui import QLinearGradient
    t = current()["tint"]
    if not t:
        return None
    if t[0] == "custom":
        return qt_gradient(_custom["fill"], rect, FILL_MAX), 1.0
    if t[0] == "grad":
        g = QLinearGradient(rect.topLeft(), rect.bottomRight())
        g.setColorAt(0, QColor(t[1]))
        g.setColorAt(1, QColor(t[2]))
        return g, t[3]
    if t[0] == "auto":
        if _auto is None:
            return None
        return QColor(*[int(v) for v in _auto[0]]), t[1]
    return QColor(t[0]), t[1]


def preview(skin_id):
    """Для карточки темы в каталоге: (цвет или пара цветов стекла, сила, кромка, свечение, акцент, акцент2, тёмная)."""
    s = SKINS[skin_id]
    t = s["tint"]
    if skin_id == "custom":  # свою тему карточка рисует сама (градиенты, раскладка свечения) — здесь лишь цвета
        c = _custom or custom_spec()
        acc = _stops(c["accent"])
        rim = _stops(c["rim"])
        return None, 0.0, (rim[0][1], rim[-1][1]), None, acc[0][1], acc[-1][1], custom_dark(c)
    if t is None:
        tint, k = None, 0.0
    elif t[0] == "grad":
        tint, k = (QColor(t[1]), QColor(t[2])), t[3]
    elif t[0] == "auto":
        auto = _auto if _current == "auto" else _from_wallpaper()
        tint, k = (QColor(*[int(v) for v in auto[0]]) if auto else None), t[1]
        if auto:
            rim = QColor(auto[1]).lighter(130)
            return tint, k, (rim, rim), None, auto[1], auto[2], False
    else:
        tint, k = QColor(t[0]), t[1]
    r = s["rim"]
    if not r or r[0] == "auto":
        rim = (QColor(255, 255, 255), QColor(255, 255, 255))
    elif r[0] == "grad":
        rim = (QColor(r[1]), QColor(r[2]))
    elif r[0] == "top":  # свет сверху: снизу кромки почти нет (карточка темы берёт прозрачность отсюда)
        rim = (QColor(r[1]), QColor(255, 255, 255, 12))
    else:
        rim = (QColor(r[0]), QColor(r[0]))
    acc = QColor(s["accent"]) if s["accent"] != "auto" else QColor("#2f6bff")
    acc2 = QColor(s["accent2"]) if s["accent2"] != "auto" else QColor("#36c6ff")
    return tint, k, rim, glow_colors(s), acc, acc2, bool(s["dark"])


LIGHTS = ("#ff3b4e", "#ffc94d", "#3fdc7a", "#4aa8ff")  # цвета гирлянды по кругу: красный, золотой, зелёный, синий
LIGHTS_STEP = 0.7  # раз в столько секунд огоньки перемигиваются


def has_lights():
    return bool(current().get("lights"))


def paint_lights(p, rect, radius, phase, spacing=30.0, size=1.0, palette=None):
    """Гирлянда по краю скруглённой карточки rect: огонёк каждые spacing точек, phase (0/1) — какие горят ярко
    (чётные или нечётные; погасшие — тусклые, как настоящая лампочка между вспышками). Ореол заходит за край
    на ~10·size точек."""
    from PySide6.QtCore import QPointF, Qt
    from PySide6.QtGui import QPainterPath, QRadialGradient
    # у темы свои цвета огоньков (lights — список) или общие LIGHTS («Ёлка»: lights=True)
    pal = palette if isinstance(palette, (tuple, list)) else current().get("lights")
    pal = pal if isinstance(pal, (tuple, list)) else LIGHTS
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    n = max(8, int(path.length() / spacing) // 2 * 2)  # чётное — чтобы по кругу чередование не сбивалось
    p.save()
    p.setPen(Qt.NoPen)
    for i in range(n):
        at = path.pointAtPercent((i + 0.5) / n)
        col = QColor(pal[i % len(pal)])
        on = (i + phase) % 2 == 0
        halo = QRadialGradient(at, 10 * size)
        c = QColor(col)
        c.setAlpha(150 if on else 30)
        halo.setColorAt(0, c)
        c = QColor(col)
        c.setAlpha(0)
        halo.setColorAt(1, c)
        p.setBrush(halo)
        p.drawEllipse(at, 10 * size, 10 * size)
        core = QColor(col).lighter(150) if on else QColor(col).darker(170)
        core.setAlpha(255 if on else 170)
        p.setBrush(core)
        p.drawEllipse(at, 3.2 * size, 3.2 * size)
        if on:  # белая точка-блик в середине горящей лампочки
            p.setBrush(QColor(255, 255, 255, 200))
            p.drawEllipse(at, 1.2 * size, 1.2 * size)
    p.restore()


def paint_snowcap(p, rect, radius, level=1.0):
    """Сугроб на верхнем крае карточки rect («Ёлка» со снегом): неровная шапка снега, к углам сходит на нет,
    снизу чуть свисает на стекло. Форма зависит только от ширины — у одинаковых виджетов одинаковая."""
    import math
    import random
    from PySide6.QtCore import QPointF, Qt
    from PySide6.QtGui import QLinearGradient, QPainterPath
    rnd = random.Random(int(rect.width()))
    x0, x1 = rect.left() + radius * 0.7, rect.right() - radius * 0.7
    top = rect.top()
    ph = [rnd.uniform(0, 6.283) for _ in range(3)]
    fr = [rnd.uniform(0.018, 0.03), rnd.uniform(0.045, 0.07), rnd.uniform(0.11, 0.16)]

    def height(x):
        u = (x - x0) / max(1.0, x1 - x0)
        edge = math.sin(math.pi * min(1.0, max(0.0, u))) ** 0.45  # к углам — на нет
        wav = 1 + 0.35 * math.sin(x * fr[0] + ph[0]) + 0.2 * math.sin(x * fr[1] + ph[1]) + 0.1 * math.sin(x * fr[2] + ph[2])
        return 9.0 * level * edge * wav

    def hang(x):
        u = (x - x0) / max(1.0, x1 - x0)
        edge = math.sin(math.pi * min(1.0, max(0.0, u))) ** 0.8
        return 2.2 * min(1.0, level * 1.5) * edge * (1 + 0.5 * math.sin(x * 0.09 + ph[2]))

    n = max(16, int((x1 - x0) / 4))
    xs = [x0 + (x1 - x0) * i / n for i in range(n + 1)]
    path = QPainterPath(QPointF(x0, top))
    for x in xs:
        path.lineTo(QPointF(x, top - height(x)))
    for x in reversed(xs):
        path.lineTo(QPointF(x, top + hang(x)))
    path.closeSubpath()
    p.save()
    p.setPen(Qt.NoPen)
    p.setBrush(QColor(0, 20, 40, 45))  # тень под снегом на стекле
    p.drawPath(path.translated(0, 1.6))
    g = QLinearGradient(0, top - 9, 0, top + 3)
    g.setColorAt(0, QColor(255, 255, 255, 250))
    g.setColorAt(1, QColor(214, 228, 244, 245))
    p.setBrush(g)
    p.drawPath(path)
    # капли-комочки, свисающие с края
    for _ in range(max(2, int((x1 - x0) / 90)) if level > 0.6 else 0):
        x = rnd.uniform(x0 + 20, x1 - 20)
        r = rnd.uniform(1.6, 2.6)
        p.drawEllipse(QPointF(x, top + hang(x) + r * 0.6), r, r * 1.15)
    p.restore()


# ---------- полоска прогресса «комета» (плеер и остров) ----------
# Пройденное светлеет к голове, у головы — вытянутое мягкое свечение. Нажали, чтобы перемотать, — комета
# стягивается в круглую точку, её и тянут; отпустили — снова комета.

class Morph:
    """Плавный переход 0 (комета) <-> 1 (точка) за dur секунд; кто рисует, перерисовывает, пока moving()."""

    def __init__(self, dur=0.2):
        import time
        self._time = time.monotonic
        self.dur, self.v, self.target, self.at = dur, 0.0, 0.0, 0.0

    def set(self, target):
        target = float(target)
        if target != self.target:
            self.v, self.target, self.at = self.value(), target, self._time()

    def value(self):
        t = min(1.0, (self._time() - self.at) / self.dur)
        t = 1 - (1 - t) ** 3  # быстро в начале, мягко в конце
        return self.v + (self.target - self.v) * t

    def moving(self):
        return self._time() - self.at < self.dur


_TAILS = {}


def _comet_tail(tail, T, rgb, a, dpr=1.0):
    """Картинка следа кометы (вершина справа), снята с плеера ColorOS (скрин 11.12.2026, полоска 12 px):
    у головы света почти нет, пик в ~4 толщинах позади, дальше гаснет к ~32 толщинам; полуширина растёт
    назад линейно (0.5T + 0.14·d) — клин. Считается один раз на размер, во float — без ступенек."""
    key = (tail, T, rgb, a, round(dpr, 2))
    img = _TAILS.get(key)
    if img is not None:
        return img
    from PySide6.QtGui import QImage
    reach = 0.5 * T + 0.14 * tail                                         # полуширина в конце хвоста
    W, H = max(1, int(tail * dpr)), max(1, int(2 * (reach * 2.2 + T) * dpr))
    d = (W - 1 - np.arange(W, dtype=np.float32)) / dpr                   # px позади головы
    y = (np.arange(H, dtype=np.float32) - (H - 1) / 2) / dpr             # px от оси
    half = 0.5 * T + 0.14 * d                                             # полуширина на полувысоте
    across = np.exp(-0.693 * (y[:, None] / half[None, :]) ** 2)
    along = 0.68 * (1 - np.exp(-d / (1.2 * T))) * np.exp(-np.maximum(0, d - 3.5 * T) / (9 * T))
    along *= np.clip((tail - d) / (3 * T), 0, 1)                         # у края картинки — в ноль
    alpha = np.clip(a * across * along[None, :], 0, 1)
    c = QColor(rgb)
    buf = np.empty((H, W, 4), np.uint8)                                  # BGRA, премультиплицированный
    buf[..., 0] = np.round(alpha * c.blue()).astype(np.uint8)
    buf[..., 1] = np.round(alpha * c.green()).astype(np.uint8)
    buf[..., 2] = np.round(alpha * c.red()).astype(np.uint8)
    buf[..., 3] = np.round(alpha * 255).astype(np.uint8)
    img = QImage(buf.data, W, H, W * 4, QImage.Format_ARGB32_Premultiplied).copy()
    img.setDevicePixelRatio(dpr)
    if len(_TAILS) > 64:
        _TAILS.clear()
    _TAILS[key] = img
    return img


def paint_comet(p, bar, frac, fg, morph=0.0, glow=None):
    """bar — QRectF полоски, frac — пройдено 0..1, fg — цвет текста, morph — 0 комета, 1 точка (тянут),
    glow — цвет свечения (по умолчанию fg). Конец пройденного — тупой, круглый; за ним назад тянется
    треугольный след света, как хвост кометы (перед головой света нет)."""
    from PySide6.QtCore import QPointF, QRectF, Qt
    from PySide6.QtGui import QLinearGradient, QPainterPath, QRadialGradient
    m = max(0.0, min(1.0, morph))
    h = bar.height()
    rr = h / 2
    frac = max(0.0, min(1.0, frac))
    hx = bar.left() + rr + (bar.width() - h) * frac  # центр круглого конца
    cy = bar.center().y()
    p.save()
    p.setPen(Qt.NoPen)
    track = QColor(fg)
    track.setAlphaF(0.18)
    p.setBrush(track)
    p.drawRoundedRect(bar, rr, rr)
    # хвост света: клин позади головы — ярко у неё, расходится треугольником и гаснет влево
    tail = min(32 * h, max(0.0, hx - bar.left()) + 2 * h)  # след ~32 толщины полоски (как на ColorOS)
    a = 1.0 - m
    if QColor(glow or fg).lightness() < 128:  # светлая тема: тёмный свет — как пятно, вдвое слабее
        a *= 0.5
    if tail > 4 and a > 0.01:
        # след кометы — клин: вершина у головы, назад расходится треугольником и гаснет
        img = _comet_tail(int(round(tail)), round(h, 1), QColor(glow or fg).rgb(), round(a, 2),
                          p.device().devicePixelRatioF() if p.device() else 1.0)
        tip = hx + rr
        p.drawImage(QRectF(tip - tail, cy - img.height() / 2 / img.devicePixelRatio(), tail,
                           img.height() / img.devicePixelRatio()), img)
    # пройденное: сплошное, к голове чуть ярче, конец тупой
    done = QRectF(bar.left(), bar.top(), hx + rr - bar.left(), h)
    grad = QLinearGradient(done.topLeft(), done.topRight())
    c0, c1 = QColor(fg), QColor(fg)
    c0.setAlphaF(0.66 + 0.34 * m)
    c1.setAlphaF(1.0)
    cm = QColor(fg)
    cm.setAlphaF(0.9 + 0.1 * m)
    span = max(done.width(), 1)
    grad.setColorAt(0, c0)  # сзади ровно (66%), на последних ~12 толщинах плавно до белого
    grad.setColorAt(max(0.0, 1 - 12 * h / span), c0)
    grad.setColorAt(max(0.0, 1 - 5 * h / span), cm)
    grad.setColorAt(1, c1)
    p.setBrush(grad)
    p.drawRoundedRect(done, rr, rr)
    # тянут: круглый конец раздувается в точку
    if m > 0:
        p.setBrush(fg)
        p.drawEllipse(QPointF(hx, cy), rr + (6.5 - rr) * m, rr + (6.5 - rr) * m)
    p.restore()
