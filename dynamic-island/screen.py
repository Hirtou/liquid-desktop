"""Экран через WinAPI: снимок куска экрана под островом (для стекла), «не попадать в снимки», клавиша скриншота,
что впереди (игра на весь экран). Всё, что трогает снимок, работает и в фоновом потоке."""
import applog
import ctypes
import os
import threading
from ctypes import wintypes as wt

import numpy as np
from PySide6.QtCore import QObject, Qt, Signal
from PySide6.QtGui import QColor, QImage

user32, gdi32 = ctypes.windll.user32, ctypes.windll.gdi32
user32.GetDC.restype = wt.HDC
user32.GetDC.argtypes = [wt.HWND]
user32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]
user32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
user32.MonitorFromWindow.restype = wt.HANDLE
user32.MonitorFromWindow.argtypes = [wt.HWND, wt.DWORD]
user32.GetMonitorInfoW.argtypes = [wt.HANDLE, ctypes.c_void_p]
user32.SetWindowDisplayAffinity.argtypes = [wt.HWND, wt.DWORD]
user32.GetWindowDisplayAffinity.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
user32.GetForegroundWindow.restype = wt.HWND
user32.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
gdi32.CreateCompatibleDC.restype = wt.HDC
gdi32.CreateCompatibleDC.argtypes = [wt.HDC]
gdi32.CreateDIBSection.restype = wt.HBITMAP
gdi32.CreateDIBSection.argtypes = [wt.HDC, ctypes.c_void_p, wt.UINT, ctypes.c_void_p, wt.HANDLE, wt.DWORD]
gdi32.SelectObject.restype = wt.HGDIOBJ
gdi32.SelectObject.argtypes = [wt.HDC, wt.HGDIOBJ]
gdi32.BitBlt.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.HDC,
                         ctypes.c_int, ctypes.c_int, wt.DWORD]
gdi32.DeleteObject.argtypes = [wt.HGDIOBJ]
gdi32.DeleteDC.argtypes = [wt.HDC]
user32.PrintWindow.argtypes = [wt.HWND, wt.HDC, wt.UINT]
user32.GetWindowLongW.argtypes = [wt.HWND, ctypes.c_int]
user32.IsWindowVisible.argtypes = [wt.HWND]
user32.IsIconic.argtypes = [wt.HWND]
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
ctypes.windll.dwmapi.DwmGetWindowAttribute.argtypes = [wt.HWND, wt.DWORD, ctypes.c_void_p, wt.DWORD]


class _BMI(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG), ("biPlanes", wt.WORD),
                ("biBitCount", wt.WORD), ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
                ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG), ("biClrUsed", wt.DWORD),
                ("biClrImportant", wt.DWORD)]


class _MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", wt.RECT), ("rcWork", wt.RECT), ("dwFlags", wt.DWORD)]


def exclude_from_capture(hwnd):
    """Окно не попадает в снимки экрана — значит, можно снимать то, что под ним. -> получилось ли
    (на Windows 10 до версии 2004 такого нет; сразу после входа в систему бывает, что не с первого раза)."""
    user32.SetWindowDisplayAffinity(hwnd, 0x11)  # WDA_EXCLUDEFROMCAPTURE
    return excluded(hwnd)


def excluded(hwnd):
    """Окна точно нет в снимках экрана?"""
    mode = wt.DWORD(0)
    return bool(user32.GetWindowDisplayAffinity(hwnd, ctypes.byref(mode))) and mode.value == 0x11


def refresh_timezone():
    """Часовой пояс сменили (переезд, «летнее время») — Python сам этого не замечает до перезапуска."""
    try:
        ctypes.cdll.ucrtbase._tzset()
    except (OSError, AttributeError):
        pass


def include_in_capture(hwnd):
    user32.SetWindowDisplayAffinity(hwnd, 0)


# ---------- снимок и размытие ----------

def grab_small(x, y, w, h, sw, sh):
    """Кусок экрана (физ. пиксели) -> уменьшенный до sw×sh RGB-массив (сглаженно, силами Qt)."""
    sdc = user32.GetDC(None)
    mdc = gdi32.CreateCompatibleDC(sdc)
    bmi = _BMI(ctypes.sizeof(_BMI), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        gdi32.BitBlt(mdc, 0, 0, w, h, sdc, x, y, 0x00CC0020)  # SRCCOPY
        buf = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (h, w * 4))
        img = QImage(buf.data, w, h, w * 4, QImage.Format_RGB32)  # память снимка жива, пока Qt её читает
        img = img.scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
        out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
        return out.reshape(sh, img.bytesPerLine())[:, :sw * 3].reshape(sh, sw, 3).copy()
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(None, sdc)


_WALL = {"key": None, "img": None}


_WPE = {"at": 0.0, "wins": []}


def _wpe_windows():
    """[(hwnd, (l, t, r, b))] — большие видимые окна Wallpaper Engine (физ. пиксели); раз в 2 с заново."""
    import time
    now = time.monotonic()
    if now - _WPE["at"] < 2.0:
        return _WPE["wins"]
    _WPE["at"] = now
    try:
        import psutil
        pids = {p.pid for p in psutil.process_iter(["name"])
                if (p.info["name"] or "").lower() in ("wallpaper32.exe", "wallpaper64.exe")}
    except Exception:
        pids = set()
    out = []
    if pids:
        pid = wt.DWORD()

        def add(hw):
            user32.GetWindowThreadProcessId(hw, ctypes.byref(pid))
            if pid.value in pids and user32.IsWindowVisible(hw):
                r = wt.RECT()
                user32.GetWindowRect(hw, ctypes.byref(r))
                if r.right - r.left >= 320 and r.bottom - r.top >= 200:
                    out.append((hw, (r.left, r.top, r.right, r.bottom)))

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def child(hw, _):
            add(hw)
            return True

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def top(hw, _):
            add(hw)
            user32.EnumChildWindows(hw, child, 0)
            return True
        user32.EnumWindows(top, 0)
    _WPE["wins"] = out
    return out


def _wpe_small(x, y, w, h, sw, sh):
    """Кадр живых обоев прямо из окна Wallpaper Engine (наших окон в нём нет) -> sw×sh RGB или None."""
    cx, cy = x + w // 2, y + h // 2
    hit = next(((hw, r) for hw, r in _wpe_windows() if r[0] <= cx < r[2] and r[1] <= cy < r[3]), None)
    if hit is None:
        return None
    hw, (l, t, r, b) = hit
    x0, y0, x1, y1 = max(x, l), max(y, t), min(x + w, r), min(y + h, b)
    if x0 >= x1 or y0 >= y1:
        return None
    gw, gh = x1 - x0, y1 - y0
    wdc = user32.GetDC(hw)
    if not wdc:
        return None
    mdc = gdi32.CreateCompatibleDC(wdc)
    bmi = _BMI(ctypes.sizeof(_BMI), gw, -gh, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        if not gdi32.BitBlt(mdc, 0, 0, gw, gh, wdc, x0 - l, y0 - t, 0x00CC0020):
            return None
        buf = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (gh, gw * 4))
        img = QImage(buf.data, gw, gh, gw * 4, QImage.Format_RGB32)
        img = img.scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
        out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
        return out.reshape(sh, img.bytesPerLine())[:, :sw * 3].reshape(sh, sw, 3).copy()
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(hw, wdc)


_SKIP_UNDER = {"Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"}


def _windows_under(x, y, limit=4):
    """Окна чужих программ в точке (x, y) (физ. пиксели), сверху вниз, до рабочего стола: [(hwnd, rect), ...].
    Свои окна, невидимые, свёрнутые, спрятанные системой (cloaked) и сквозные оверлеи (FPS-счётчики) не считаем."""
    own = os.getpid()
    found = []
    pid = wt.DWORD()
    cloaked = ctypes.c_int()
    cls = ctypes.create_unicode_buffer(64)

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hw, _):
        if not user32.IsWindowVisible(hw) or user32.IsIconic(hw):
            return True
        user32.GetWindowThreadProcessId(hw, ctypes.byref(pid))
        if pid.value == own:
            return True
        r = wt.RECT()
        user32.GetWindowRect(hw, ctypes.byref(r))
        if not (r.left <= x < r.right and r.top <= y < r.bottom):
            return True
        ex = user32.GetWindowLongW(hw, -20)  # GWL_EXSTYLE
        if ex & 0x20 and ex & 0x80000:  # WS_EX_TRANSPARENT + WS_EX_LAYERED — сквозь него кликают, это оверлей
            return True
        if ctypes.windll.dwmapi.DwmGetWindowAttribute(hw, 14, ctypes.byref(cloaked), 4) == 0 and cloaked.value:
            return True
        user32.GetClassNameW(hw, cls, 64)
        if cls.value in _SKIP_UNDER:
            return False  # дошли до рабочего стола
        if cls.value == "ApplicationFrameWindow":
            # рамка приложений из Магазина («Параметры», «Калькулятор»): PrintWindow даёт ровную заливку без
            # содержимого — рисует его окно ниже (Windows.UI.Core.CoreWindow), его и берём
            return True
        found.append((hw, (r.left, r.top, r.right, r.bottom)))
        return len(found) < limit
    user32.EnumWindows(each, 0)
    return found


def _print_small(hw, rect, x, y, w, h, sw, sh):
    """Кусок окна hw (PrintWindow: окно само рисует себя, нас в этой картинке нет) -> sw×sh RGB или None."""
    l, t, r, b = rect
    ww, wh = r - l, b - t
    if ww <= 0 or wh <= 0:
        return None
    sdc = user32.GetDC(None)
    mdc = gdi32.CreateCompatibleDC(sdc)
    bmi = _BMI(ctypes.sizeof(_BMI), ww, -wh, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        if not user32.PrintWindow(hw, mdc, 2):  # PW_RENDERFULLCONTENT — и окна на DirectX/Chromium
            return None
        x0, y0 = max(0, x - l), max(0, y - t)
        x1, y1 = min(ww, x + w - l), min(wh, y + h - t)
        if x0 >= x1 or y0 >= y1:
            return None
        buf = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (wh, ww, 4))
        part = np.ascontiguousarray(buf[y0:y1, x0:x1])
        # где окно на самом деле под островом (в пикселях снимка острова): остальное потом — обоями
        cov = (x0 - (x - l), y0 - (y - t), x1 - (x - l), y1 - (y - t))
        # кусок острова за краем окна — пока краевыми пикселями (под маской их заменят обои)
        pads = ((y0 - (y - t), (y + h - t) - y1), (x0 - (x - l), (x + w - l) - x1), (0, 0))
        if any(a or z for a, z in pads):
            part = np.pad(part, pads, mode="edge")
        img = QImage(part.data, part.shape[1], part.shape[0], part.shape[1] * 4, QImage.Format_RGB32)
        img = img.scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
        out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
        return out.reshape(sh, img.bytesPerLine())[:, :sw * 3].reshape(sh, sw, 3).copy(), cov
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(None, sdc)


_DESK = {"at": 0.0, "arr": None, "org": (0, 0)}


def _desk_small(x, y, w, h, sw, sh):
    """Кусок окна рабочего стола (Progman: живые обои и ярлыки, нас в нём нет) -> sw×sh RGB или None.
    Снимок всего окна дорогой (~27 мс): один кадр на 0.15 с, капсула, капли и погода режутся из него
    (по снимку на кусок остров ел 83% ядра)."""
    import time
    now = time.monotonic()
    if _DESK["arr"] is None or now - _DESK["at"] > 0.15:
        prog = user32.FindWindowW("Progman", None)
        if not prog:
            return None
        r = wt.RECT()
        user32.GetWindowRect(prog, ctypes.byref(r))
        ww, wh = r.right - r.left, r.bottom - r.top
        if ww <= 0 or wh <= 0:
            return None
        sdc = user32.GetDC(None)
        mdc = gdi32.CreateCompatibleDC(sdc)
        bmi = _BMI(ctypes.sizeof(_BMI), ww, -wh, 1, 32, 0, 0, 0, 0, 0, 0)
        bits = ctypes.c_void_p()
        bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
        old = gdi32.SelectObject(mdc, bmp)
        try:
            ok = user32.PrintWindow(prog, mdc, 2)
            arr = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (wh, ww, 4)).copy() if ok else None
        finally:
            gdi32.SelectObject(mdc, old)
            gdi32.DeleteObject(bmp)
            gdi32.DeleteDC(mdc)
            user32.ReleaseDC(None, sdc)
        _DESK.update(at=time.monotonic(), arr=arr, org=(r.left, r.top))
    arr, (ox, oy) = _DESK["arr"], _DESK["org"]
    if arr is None:
        return None
    H, W = arr.shape[:2]
    x0, y0, x1, y1 = max(0, x - ox), max(0, y - oy), min(W, x + w - ox), min(H, y + h - oy)
    if x0 >= x1 or y0 >= y1:
        return None
    part = np.ascontiguousarray(arr[y0:y1, x0:x1])
    pads = ((y0 - (y - oy), (y + h - oy) - y1), (x0 - (x - ox), (x + w - ox) - x1), (0, 0))
    if any(a or z for a, z in pads):
        part = np.ascontiguousarray(np.pad(part, pads, mode="edge"))
    img = QImage(part.data, part.shape[1], part.shape[0], part.shape[1] * 4, QImage.Format_RGB32)
    img = img.scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
    out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
    got = out.reshape(sh, img.bytesPerLine())[:, :sw * 3].reshape(sh, sw, 3).copy()
    return None if int(got.max()) < 6 else got


def under_small(x, y, w, h, sw, sh):
    """«Видно в стримах»: что под островом, не снимая экран (на экране мы видны — сняли бы себя).
    Под островом окно — оно само рисует себя в картинку (PrintWindow); рабочий стол — кадр живых обоев или обои."""
    # Не всякое окно умеет нарисовать себя: рамка приложений из Магазина («Параметры» — ApplicationFrameHost)
    # отдаёт ровную заливку, без содержимого. Такое пропускаем — следующее окно (их CoreWindow) рисует как надо
    # окно ищем у нижнего края капсулы (капсула — верх окна острова, от ~4% до ~22% его высоты), а не под
    # серединой окна острова: окно, подъехавшее к острову снизу, иначе считалось «под ним» — и его тёмный
    # верхний край растягивался на всё стекло (капсула чернела, 05.12.2026). У нижнего края — чтобы окно,
    # закрывшее капсулу хотя бы наполовину, уже попадало в стекло (выше его края — обои, см. маску ниже)
    for hw, rect in _windows_under(x + w // 2, y + max(1, h * 20 // 100)):
        try:
            res = _print_small(hw, rect, x, y, w, h, sw, sh)
        except Exception:
            res = None
        got, cov = res if res is not None else (None, None)
        if got is not None and (float(got.std()) >= 1.5 or float(got.mean()) > 1.0):
            if cov == (0, 0, w, h):
                return got
            # окно закрывает остров не целиком — за его краем обои, а не растянутый край окна
            base = wallpaper_small(x, y, w, h, sw, sh)
            xs = (np.arange(sw) + 0.5) * w / sw
            ys = (np.arange(sh) + 0.5) * h / sh
            inside = ((ys >= cov[1]) & (ys < cov[3]))[:, None] & ((xs >= cov[0]) & (xs < cov[2]))[None, :]
            return np.where(inside[..., None], got, base)
        # совсем чёрное и ровное — окно себя не нарисовало, пробуем следующее
    return wallpaper_small(x, y, w, h, sw, sh)


def wallpaper_small(x, y, w, h, sw, sh):
    """Кусок обоев (физ. пиксели экрана) -> уменьшенный sw×sh RGB-массив. Для «видно в стримах»: остров тогда
    не прячется от снимков и снять экран под собой не может (снял бы сам себя) — стекло из обоев.
    Идут живые обои (Wallpaper Engine) — кадр из их окна; нет — картинка обоев Windows."""
    live = _wpe_small(x, y, w, h, sw, sh)
    if live is not None and int(live.max()) < 6:
        # обои-сцена на DirectX: с DC окна Wallpaper Engine кадр чёрный (остров был чёрной капсулой, 03.12.2026).
        # Окно рабочего стола целиком (PrintWindow) рисует и её — кадр оттуда, не чаще 10 раз в секунду
        live = _desk_small(x, y, w, h, sw, sh)
    if live is not None:
        return live
    buf = ctypes.create_unicode_buffer(520)
    user32.SystemParametersInfoW(0x73, 520, buf, 0)  # SPI_GETDESKWALLPAPER
    path = buf.value
    if not path or not os.path.exists(path):
        path = os.path.expandvars(r"%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper")
    sw_, sh_ = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)  # главный экран, физ. пиксели
    try:
        key = (path, os.path.getmtime(path), sw_, sh_)
    except OSError:
        key = (path, 0, sw_, sh_)
    if _WALL["key"] != key:
        img = QImage(path)
        if img.isNull():
            img = QImage(sw_, sh_, QImage.Format_RGB32)
            img.fill(QColor(40, 42, 50))
        # как «Заполнение» в Windows: по меньшей стороне, лишнее по краям обрезано
        img = img.scaled(sw_, sh_, Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
        img = img.copy((img.width() - sw_) // 2, (img.height() - sh_) // 2, sw_, sh_).convertToFormat(QImage.Format_RGB32)
        _WALL["key"], _WALL["img"] = key, img
    part = _WALL["img"].copy(x, y, w, h).scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation)
    part = part.convertToFormat(QImage.Format_RGB888)
    out = np.frombuffer(part.constBits(), np.uint8, part.sizeInBytes())
    return out.reshape(sh, part.bytesPerLine())[:, :sw * 3].reshape(sh, sw, 3).copy()


def _box(a, r, axis):
    pad = [(0, 0)] * a.ndim
    pad[axis] = (r + 1, r)
    c = np.cumsum(np.pad(a, pad, mode="edge"), axis=axis)
    n = a.shape[axis]
    hi = [slice(None)] * a.ndim
    lo = [slice(None)] * a.ndim
    hi[axis], lo[axis] = slice(2 * r + 1, 2 * r + 1 + n), slice(0, n)
    return (c[tuple(hi)] - c[tuple(lo)]) / (2 * r + 1)


def blur(a, r):
    for _ in range(3):  # три box-размытия ≈ гаусс
        a = _box(_box(a, r, 0), r, 1)
    return a


TO_LIGHT, TO_DARK = 0.40, 0.34  # авто-тема: фон светлее — светлая, темнее — тёмная (между — как была)


def frosted(x, y, w, h, radius=2, haze=50, theme="dark", prev_dark=True, wallpaper=False):
    """Что под окном острова -> (готовое стекло, яркость фона 0..1). Фоновый поток.
    Маленькая картинка (её растягивает painter); radius — размытие в уменьшенной копии.
    Цвет считается ровно как у стекла виджетов (их glass.render): та же насыщенность, то же притемнение
    и та же дымка по «замутнению» — чтобы остров с настройкой «как у виджетов» и выглядел как виджеты.
    Раньше дымку клал сам остров, своей формулой (не меньше 45% тёмного), и был заметно темнее виджетов."""
    take = under_small if wallpaper else grab_small  # «видно в стримах»: окно под островом / обои, не экран
    small = take(x, y, w, h, max(8, w // 6), max(4, h // 6)).astype(np.float32) / 255
    if radius > 0:  # дробный радиус (шкала ползунка — island.blur_radius): смесь двух соседних целых
        lo = int(radius)
        f = radius - lo
        a = blur(small, lo) if lo > 0 else small
        small = a if f < 0.02 else a * (1 - f) + blur(small, lo + 1) * f
    lum = float((small[..., 0] * 0.3 + small[..., 1] * 0.59 + small[..., 2] * 0.11).mean())
    dark = theme == "dark" if theme in ("dark", "light") else lum < (TO_LIGHT if prev_dark else TO_DARK)
    gray = small.mean(axis=2, keepdims=True)
    vivid = 0.0 if haze >= 0 else min(1.0, haze / -50)  # замутнение в минусе — цвета сочнее
    t = max(0, min(100, haze)) / 100
    if dark:
        k = 0.95 * t ** 0.9
        small = (gray + (small - gray) * (0.5 + 0.6 * vivid)) * (0.8 + 0.15 * vivid)
        small = small * (1 - k) + np.array([0.12, 0.12, 0.14], np.float32) * k
    else:
        k = 0.97 * t ** 0.5
        small = gray + (small - gray) * (1.15 + 0.35 * vivid)
        small = small * (1 - k) + np.array([0.93, 0.93, 0.95], np.float32) * k
    small = _readable(np.clip(small, 0, 1), dark)
    out = np.ascontiguousarray((small * 255).astype(np.uint8))
    return QImage(out.data, out.shape[1], out.shape[0], out.shape[1] * 3, QImage.Format_RGB888).copy(), lum


READ_CONTRAST = 3.5  # как у стекла виджетов (glass._readable)


def _lum_lin(c):
    lin = c * c * (0.55 + 0.45 * c)  # ≈ c^2.2
    return lin[..., 0] * 0.2126 + lin[..., 1] * 0.7152 + lin[..., 2] * 0.0722


def _readable(small, dark):
    """Страховка читаемости, как у виджетов: стекло над очень светлым (тёмная тема) или очень тёмным (светлая)
    мягко темнеет / светлеет — ровно настолько, чтобы текст острова читался у 90% капсулы (контраст ≥ 3.5)."""
    fg = 0.92 if dark else 0.0123
    limit = (fg + 0.05) / READ_CONTRAST - 0.05 if dark else READ_CONTRAST * (fg + 0.05) - 0.05
    target = 0.05 if dark else 0.97
    q = 90 if dark else 10

    def bad(t):
        v = float(np.percentile(_lum_lin(small + (target - small) * t), q))
        return v > limit if dark else v < limit
    if not bad(0.0):
        return small
    lo, hi = 0.0, 1.0
    for _ in range(6):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if bad(mid) else (lo, mid)
    return small + (target - small) * hi


# ---------- что впереди ----------

def window_rect(hwnd):
    """Окно и его монитор в физических пикселях: (l, t, r, b), (l, t, r, b)."""
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    mi = _MONITORINFO(ctypes.sizeof(_MONITORINFO))
    user32.GetMonitorInfoW(user32.MonitorFromWindow(hwnd, 2), ctypes.byref(mi))
    m = mi.rcMonitor
    return (r.left, r.top, r.right, r.bottom), (m.left, m.top, m.right, m.bottom)


SHELL = {"Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"}


# «Видно в стримах» — «Только пока открыт OBS»: программы для стримов и записи экрана
STREAM_APPS = {"obs64.exe", "obs32.exe", "obs.exe", "streamlabs obs.exe", "streamlabs desktop.exe",
               "xsplit.core.exe", "twitchstudio.exe", "vmix.exe", "vmix64.exe"}
_STREAM = {"at": -1e9, "on": False}


def streaming_app_running(max_age=3.0):
    """Запущен OBS (Streamlabs, XSplit, Twitch Studio, vMix)? Список процессов — не чаще раза в max_age секунд."""
    import time
    now = time.monotonic()
    if now - _STREAM["at"] > max_age:
        _STREAM["at"] = now
        try:
            import psutil
            _STREAM["on"] = any((p.info["name"] or "").lower() in STREAM_APPS for p in psutil.process_iter(["name"]))
        except Exception:
            pass
    return _STREAM["on"]


def fullscreen_monitor():
    """Монитор (физ. пиксели), который целиком занимает окно впереди (игра, видео), или None."""
    hwnd = user32.GetForegroundWindow()
    if not hwnd:
        return None
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(hwnd, buf, 256)
    if buf.value in SHELL:
        return None
    if user32.IsZoomed(hwnd) and user32.GetWindowLongW(hwnd, -16) & 0x00C00000:
        # развёрнутое окно с заголовком — не игра: при панели задач в автоскрытии оно ровно во весь монитор,
        # и остров прятался в каждом развёрнутом браузере. Без заголовка — полный экран: Edge и Chrome
        # по F11 и видео на весь экран не снимают «развёрнуто», а только убирают рамку
        return None
    win, monitor = window_rect(hwnd)
    return monitor if win == monitor else None


def caps_lock():
    return bool(user32.GetKeyState(0x14) & 1)


# ---------- клавиша скриншота ----------

WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN = 13, 0x0100, 0x0104
VK_SNAPSHOT, VK_S, VK_SHIFT, VK_LWIN, VK_RWIN = 0x2C, 0x53, 0x10, 0x5B, 0x5C
_HOOKPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, wt.WPARAM, wt.LPARAM)
user32.SetWindowsHookExW.restype = wt.HHOOK
user32.SetWindowsHookExW.argtypes = [ctypes.c_int, _HOOKPROC, wt.HINSTANCE, wt.DWORD]
user32.CallNextHookEx.restype = ctypes.c_ssize_t
user32.CallNextHookEx.argtypes = [wt.HHOOK, ctypes.c_int, wt.WPARAM, wt.LPARAM]


user32.GetMessageW.argtypes = [ctypes.c_void_p, wt.HWND, wt.UINT, wt.UINT]


class _KBD(ctypes.Structure):
    _fields_ = [("vkCode", wt.DWORD), ("scanCode", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class _KeyRelay(QObject):
    fired = Signal(object)


def watch_screenshot_keys(callback):
    """PrtSc (с любыми Alt/Win) и Win+Shift+S -> callback до того, как Windows снимет экран.
    Смотрим только эти клавиши, ничего не записываем и не глотаем."""
    def down(vk):
        return user32.GetAsyncKeyState(vk) & 0x8000

    # Перехват живёт в своём потоке со своей очередью сообщений. Windows ждёт его ответа на КАЖДОЕ нажатие
    # любой клавиши в любой программе: пока он был в главном потоке (рисование, стекло, запуск виджетов),
    # занятый главный поток задерживал ввод текста во всей системе. Теперь обычная клавиша — одно сравнение
    # и сразу ответ; главный поток ждём (не дольше 0.3 с) только на самих клавишах скриншота.
    relay = _KeyRelay()

    def run(done):
        try:
            callback()
        except Exception as _err:
            applog.error("screen.watch_screenshot_keys.run", _err)
        finally:
            done.set()
    relay.fired.connect(run)  # из потока перехвата — в главный (сигнал сам встаёт в очередь)

    def proc(code, wparam, lparam):
        if code == 0 and wparam in (WM_KEYDOWN, WM_SYSKEYDOWN):
            vk = ctypes.cast(lparam, ctypes.POINTER(_KBD))[0].vkCode
            if vk == VK_SNAPSHOT or (vk == VK_S and down(VK_SHIFT) and (down(VK_LWIN) or down(VK_RWIN))):
                try:
                    done = threading.Event()
                    relay.fired.emit(done)
                    done.wait(0.3)  # окна должны успеть показаться снимку до того, как Windows снимет экран
                except Exception as _err:
                    applog.error("screen.watch_screenshot_keys.proc", _err)
        return user32.CallNextHookEx(None, code, wparam, lparam)

    def loop():
        hook = user32.SetWindowsHookExW(WH_KEYBOARD_LL, watch_screenshot_keys.proc, None, 0)
        thread = ctypes.windll.kernel32.GetCurrentThreadId()

        def stop():  # при выходе снять перехват: иначе нажатие клавиши могло прийти в уже закрывающийся Python
            user32.UnhookWindowsHookEx(wt.HHOOK(hook))
            user32.PostThreadMessageW(thread, 0x0012, 0, 0)  # WM_QUIT — цикл ниже закончится
        import atexit
        atexit.register(stop)
        msg = wt.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            pass

    watch_screenshot_keys.proc = _HOOKPROC(proc)  # держим ссылки, иначе сборщик мусора убьёт callback
    watch_screenshot_keys.relay = relay
    threading.Thread(target=loop, daemon=True, name="screenshot-keys").start()
    return True


# ---------- горячая клавиша ----------

WM_HOTKEY = 0x0312
MODS = {"alt": 0x1, "ctrl": 0x2, "shift": 0x4, "win": 0x8}
MOD_NOREPEAT = 0x4000
user32.RegisterHotKey.argtypes = [wt.HWND, ctypes.c_int, wt.UINT, wt.UINT]
user32.UnregisterHotKey.argtypes = [wt.HWND, ctypes.c_int]


def parse_hotkey(text):
    """«ctrl+alt+i» -> (модификаторы, код клавиши) или None. Клавиша — буква, цифра или F1..F24."""
    mods, vk = MOD_NOREPEAT, None
    for part in text.lower().replace(" ", "").split("+"):
        if part in MODS:
            mods |= MODS[part]
        elif len(part) == 1 and part.isalnum():
            vk = ord(part.upper())
        elif part.startswith("f") and part[1:].isdigit() and 1 <= int(part[1:]) <= 24:
            vk = 0x70 + int(part[1:]) - 1
        else:
            return None
    return (mods, vk) if vk is not None else None


def register_hotkey(hwnd, ident, text):
    """Глобальная горячая клавиша на окно: Windows шлёт ему WM_HOTKEY. False — разбор не удался или занята."""
    parsed = parse_hotkey(text)
    if parsed is None:
        return False
    user32.UnregisterHotKey(hwnd, ident)
    return bool(user32.RegisterHotKey(hwnd, ident, *parsed))


def is_hotkey(message, ident):
    """Сообщение Windows (из nativeEvent) — наша горячая клавиша?"""
    msg = wt.MSG.from_address(int(message))
    return msg.message == WM_HOTKEY and msg.wParam == ident


# ---------- события окон: открылось, закрылось, сдвинулось, стало активным ----------

WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS = 0x0000, 0x0002
EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND = 0x0003, 0x000B
EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND = 0x0016, 0x0017
EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE = 0x8002, 0x8003, 0x800B
EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED = 0x8017, 0x8018
OBJID_WINDOW, GA_ROOT = 0, 2
_WINEVENTPROC = ctypes.WINFUNCTYPE(None, wt.HANDLE, wt.DWORD, wt.HWND, wt.LONG, wt.LONG, wt.DWORD, wt.DWORD)
user32.SetWinEventHook.restype = wt.HANDLE
user32.SetWinEventHook.argtypes = [wt.DWORD, wt.DWORD, wt.HMODULE, _WINEVENTPROC, wt.DWORD, wt.DWORD, wt.DWORD]
user32.GetAncestor.restype = wt.HWND
user32.GetAncestor.argtypes = [wt.HWND, wt.UINT]
user32.IsWindowVisible.argtypes = [wt.HWND]


def watch_windows(callback):
    """Окна верхнего уровня: открылось/закрылось, свернулось/развернулось, сдвинули, стало активным ->
    callback(hwnd, rect или None, активное ли окно сменилось). Только окна целиком (не курсор, не каретка,
    не части окон), свои окна не считаем. Зовётся в главном потоке (через очередь сообщений Qt)."""
    places = {}  # окно -> где было: «сдвинулось» без настоящего сдвига (виджеты шлют ~70 раз/с) не считаем

    def proc(hook, event, hwnd, id_object, id_child, thread, ms):
        if not hwnd or id_object != OBJID_WINDOW or id_child != 0:
            return
        if user32.GetAncestor(hwnd, GA_ROOT) != hwnd:
            return
        r = wt.RECT()
        rect = (r.left, r.top, r.right, r.bottom) if user32.GetWindowRect(hwnd, ctypes.byref(r)) else None
        if event == EVENT_OBJECT_LOCATIONCHANGE:
            if places.get(hwnd) == rect:
                return
            if len(places) > 500:
                places.clear()
        places[hwnd] = rect
        try:
            callback(hwnd, rect, event == EVENT_SYSTEM_FOREGROUND)
        except RuntimeError as _err:  # остров уже закрывается, а Windows ещё шлёт события окон — молча
            if "already deleted" not in str(_err):
                applog.error("screen.watch_windows.proc", _err)
        except Exception as _err:
            applog.error("screen.watch_windows.proc", _err)

    watch_windows.proc = _WINEVENTPROC(proc)  # держим ссылку, иначе сборщик мусора убьёт callback
    flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS
    return [user32.SetWinEventHook(lo, hi, None, watch_windows.proc, 0, 0, flags)
            for lo, hi in ((EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                           (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                           (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                           (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
                           (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                           (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED))]


user32.UnhookWinEvent.argtypes = [wt.HANDLE]


def unwatch_windows(hooks):
    for h in hooks or []:
        if h:
            user32.UnhookWinEvent(h)
