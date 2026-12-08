# Liquid Desktop — © 2026 Hirtou (https://github.com/Hirtou) · MIT License
"""Liquid Acrylic: стекло из того, что под виджетом (живой экран или обои).

Под виджетом берём картинку, размываем, у краёв «преломляем» (край как толстая
линза тянет картинку снаружи), подмешиваем молочный/тёмный оттенок.
Всё, что зависит только от размера карточки, считается один раз (кэш).
Работает в фоновом потоке: здесь нет ничего, что трогает окна Qt.
"""
import applog
from lang import tr
import ctypes
import json
import os
import threading
import time
import winreg
from ctypes import wintypes as wt
from functools import lru_cache

import numpy as np
import psutil
from PySide6.QtCore import QObject, Qt, Signal
from PySide6.QtGui import QColor, QImage, QPainter
import skins

PAD = 40          # запас вокруг карточки для размытия и преломления
BLUR_SCALE = 4    # размываем в уменьшенной копии — быстро и мягко
BLUR = 6          # сила размытия: больше — матовее, меньше — виднее, что под стеклом
EDGE = 18         # ширина «линзы» у края, px
REFRACT = 10      # сила преломления, px (у ColorOS — мягкое)
MILK = 0.68       # молочность светлого акрила: 0 — прозрачный, 1 — белый
FROST = 0.22      # изморозь тёмного акрила: тёмный фон чуть высветляется серым, цвета остаются


# ---------- WinAPI ----------

user32, gdi32 = ctypes.windll.user32, ctypes.windll.gdi32
user32.GetDC.restype = wt.HDC
user32.GetDC.argtypes = [wt.HWND]
user32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]
user32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
user32.MonitorFromWindow.restype = wt.HANDLE
user32.MonitorFromWindow.argtypes = [wt.HWND, wt.DWORD]
user32.GetMonitorInfoW.argtypes = [wt.HANDLE, ctypes.c_void_p]
user32.SetWindowDisplayAffinity.argtypes = [wt.HWND, wt.DWORD]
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


class _BMI(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG), ("biPlanes", wt.WORD),
                ("biBitCount", wt.WORD), ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
                ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG), ("biClrUsed", wt.DWORD),
                ("biClrImportant", wt.DWORD)]


class _MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", wt.RECT), ("rcWork", wt.RECT), ("dwFlags", wt.DWORD)]


def exclude_from_capture(hwnd):
    """Окно не попадает в снимки экрана — значит, можно снимать то, что под ним."""
    return bool(user32.SetWindowDisplayAffinity(hwnd, 0x11))  # WDA_EXCLUDEFROMCAPTURE


def include_in_capture(hwnd):
    """Окно снова видно на скриншотах (и в нашем снимке экрана тоже)."""
    user32.SetWindowDisplayAffinity(hwnd, 0)  # WDA_NONE


def refresh_timezone():
    """Часовой пояс сменили (переезд, «летнее время») — Python сам этого не замечает до перезапуска,
    и часы показывали время старого пояса."""
    try:
        ctypes.cdll.ucrtbase._tzset()
    except (OSError, AttributeError):
        pass


def boot_seconds():
    """Сколько секунд прошло с включения компьютера."""
    kernel32 = ctypes.windll.kernel32
    kernel32.GetTickCount64.restype = ctypes.c_ulonglong
    return kernel32.GetTickCount64() / 1000


# ---------- системный акрил Windows ----------
# Размытие того, что за окном, делает сама Windows (как у меню «Пуск»): вживую, без снимков экрана, видно и
# живые обои. Область — скруглённая карточка (SetWindowRgn), чтобы не размывалось поле под тень.

class _ACCENT(ctypes.Structure):
    _fields_ = [("state", ctypes.c_int), ("flags", ctypes.c_int), ("color", ctypes.c_uint), ("anim", ctypes.c_int)]


class _WCADATA(ctypes.Structure):
    _fields_ = [("attr", ctypes.c_int), ("data", ctypes.c_void_p), ("size", ctypes.c_size_t)]


user32.SetWindowCompositionAttribute.argtypes = [wt.HWND, ctypes.POINTER(_WCADATA)]
user32.SetWindowRgn.argtypes = [wt.HWND, wt.HRGN, wt.BOOL]
gdi32.CreateRoundRectRgn.restype = wt.HRGN


def set_backdrop(hwnd, blur, haze, dark):
    """blur (0..10): 0 — без размытия, 1..4 — лёгкое размытие Windows, 5..10 — акрил Windows;
    haze (0..100) — замутнение: сколько серой (тёмное) / молочной (светлое) дымки поверх размытого."""
    state = 2 if blur <= 0 else 3 if blur < 5 else 4  # TRANSPARENTGRADIENT / BLURBEHIND / ACRYLICBLURBEHIND
    alpha = max(1, min(255, int(2 + 2.3 * haze)))
    r, g, b = (34, 34, 38) if dark else (242, 242, 246)
    accent = _ACCENT(state, 0, (alpha << 24) | (b << 16) | (g << 8) | r, 0)
    data = _WCADATA(19, ctypes.cast(ctypes.pointer(accent), ctypes.c_void_p), ctypes.sizeof(accent))  # WCA_ACCENT_POLICY
    user32.SetWindowCompositionAttribute(hwnd, ctypes.byref(data))


def clear_backdrop(hwnd):
    accent = _ACCENT(0, 0, 0, 0)
    data = _WCADATA(19, ctypes.cast(ctypes.pointer(accent), ctypes.c_void_p), ctypes.sizeof(accent))
    user32.SetWindowCompositionAttribute(hwnd, ctypes.byref(data))
    user32.SetWindowRgn(hwnd, None, True)


def round_region(hwnd, x, y, w, h, radius):
    """Окно видно (и размыто) только в скруглённом прямоугольнике — физические пиксели окна."""
    rgn = gdi32.CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, 2 * radius, 2 * radius)
    user32.SetWindowRgn(hwnd, rgn, True)  # регион теперь принадлежит окну — удалять не надо


class Backdrop:
    """Подложка с акрилом Windows под карточкой виджета. Окна Qt прозрачные («слоистые»), а такие Windows
    размывает целиком, вместе с полем под тень и без скругления. Поэтому размывает отдельное простое окно ровно
    по карточке (скруглённое SetWindowRgn), а виджет лежит прямо над ним и рисует только содержимое."""

    _wc = None

    def __init__(self):
        if Backdrop._wc is None:
            Backdrop._proc = _WNDPROC(lambda h, m, w, l: user32.DefWindowProcW(h, m, w, l))
            Backdrop._wc = _WNDCLASS(0, Backdrop._proc, 0, 0, _kernel32.GetModuleHandleW(None), None, None, None,
                                     None, "LiquidWidgetBackdrop")
            user32.RegisterClassW(ctypes.byref(Backdrop._wc))
        # всплывающее, не активируется, не в Alt+Tab и не на панели задач
        self.hwnd = user32.CreateWindowExW(0x08000000 | 0x80, "LiquidWidgetBackdrop", "", 0x80000000,
                                           0, 0, 1, 1, None, None, _kernel32.GetModuleHandleW(None), None)
        self.geom = None
        self.look = None

    def follow(self, above, x, y, w, h, radius):
        """Встать под окно above (сразу под ним в стопке) в прямоугольник (x, y, w, h) — физические пиксели."""
        if not self.hwnd:
            return
        if self.geom != (w, h, radius):
            self.geom = (w, h, radius)
            round_region(self.hwnd, 0, 0, w, h, radius)
        # SWP_NOACTIVATE | SWP_SHOWWINDOW; вставка «после above» = сразу под ним
        user32.SetWindowPos(self.hwnd, above, x, y, w, h, 0x0010 | 0x0040)

    def style(self, blur, haze, dark):
        if self.hwnd and self.look != (blur, haze, dark):
            self.look = (blur, haze, dark)
            set_backdrop(self.hwnd, blur, haze, dark)

    def hide(self):
        if self.hwnd:
            user32.ShowWindow(self.hwnd, 0)

    def destroy(self):
        if self.hwnd and user32.IsWindow(self.hwnd):
            user32.DestroyWindow(self.hwnd)
        self.hwnd = None


# ---------- клавиши скриншота ----------

WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN = 13, 0x0100, 0x0104
VK_SNAPSHOT, VK_S, VK_SHIFT, VK_LWIN, VK_RWIN = 0x2C, 0x53, 0x10, 0x5B, 0x5C
_HOOKPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, wt.WPARAM, wt.LPARAM)
user32.SetWindowsHookExW.restype = wt.HHOOK
user32.SetWindowsHookExW.argtypes = [ctypes.c_int, _HOOKPROC, wt.HINSTANCE, wt.DWORD]
user32.CallNextHookEx.restype = ctypes.c_ssize_t
user32.CallNextHookEx.argtypes = [wt.HHOOK, ctypes.c_int, wt.WPARAM, wt.LPARAM]
user32.GetAsyncKeyState.restype = ctypes.c_short
user32.GetMessageW.argtypes = [ctypes.c_void_p, wt.HWND, wt.UINT, wt.UINT]


class _KBD(ctypes.Structure):
    _fields_ = [("vkCode", wt.DWORD), ("scanCode", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class _KeyRelay(QObject):
    fired = Signal(object)


def watch_screenshot_keys(callback):
    """Ловит PrtSc (с любыми Alt/Win) и Win+Shift+S и сразу зовёт callback — до того, как
    Windows снимет экран. Смотрим только эти клавиши, ничего не записываем и не глотаем.
    Работает в главном потоке (там крутится очередь сообщений Qt)."""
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
            applog.error("glass.watch_screenshot_keys.run", _err)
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
                    applog.error("glass.watch_screenshot_keys.proc", _err)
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


def window_rect(hwnd):
    """Окно и его монитор в физических пикселях: (l, t, r, b), (l, t, r, b)."""
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    mi = _MONITORINFO(ctypes.sizeof(_MONITORINFO))
    user32.GetMonitorInfoW(user32.MonitorFromWindow(hwnd, 2), ctypes.byref(mi))
    m = mi.rcMonitor
    return (r.left, r.top, r.right, r.bottom), (m.left, m.top, m.right, m.bottom)


_dwm = ctypes.WinDLL("dwmapi")


def cover_rect(hwnd):
    """Где окно видно на самом деле (физ. пиксели) или None, если свёрнуто. GetWindowRect включает
    невидимую рамку для растягивания (~8 px с каждой стороны) — по ней окно у края монитора «заходило»
    на соседний и замораживало стекло виджетов, которых не касалось."""
    if not hwnd or user32.IsIconic(hwnd) or not user32.IsWindowVisible(hwnd):
        return None
    r = wt.RECT()
    if _dwm.DwmGetWindowAttribute(wt.HWND(hwnd), 9, ctypes.byref(r), ctypes.sizeof(r)) != 0:  # EXTENDED_FRAME_BOUNDS
        user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def overlay_window(hwnd):
    """Окно-оверлей: не активируется или «инструмент» и прозрачное (слоистое) — оверлеи NVIDIA, Discord, Steam,
    счётчики FPS. Оно может стоять «впереди» во весь монитор, но ничего не закрывает."""
    ex = user32.GetWindowLongW(hwnd, -20) & 0xFFFFFFFF  # GWL_EXSTYLE
    layered = bool(ex & 0x80000)
    return layered and bool(ex & (0x08000000 | 0x80 | 0x20))  # NOACTIVATE | TOOLWINDOW | TRANSPARENT


def hides(cover, win, margin):
    """Окно cover закрывает карточку виджета win целиком (margin — прозрачное поле тени вокруг карточки)."""
    return cover is not None and cover[0] <= win[0] + margin and cover[1] <= win[1] + margin \
        and win[2] - margin <= cover[2] and win[3] - margin <= cover[3]


user32.GetForegroundWindow.restype = wt.HWND
user32.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]

DESKTOP_CLASSES = {"Progman", "WorkerW"}
SHELL_CLASSES = {"Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow",
                 "TopLevelWindowForOverflowXamlIsland", "XamlExplorerHostIslandWindow",
                 # «Пуск», поиск, буфер Win+V, центр уведомлений — окна во весь монитор, но это не игра:
                 # у тестера на каждое открытие виджеты уходили в игровой режим и обратно — мигали
                 "Windows.UI.Core.CoreWindow", "ForegroundStaging", "MultitaskingViewFrame",
                 # оверлеи поверх игр (NVIDIA Alt+Z, Steam) — прозрачные окна во весь экран
                 "CEF-OSC-WIDGET", "SteamOverlayWindow"}


def foreground_class():
    """Класс окна впереди — в журнал: по нему видно, что именно приняли за игру на весь экран."""
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(user32.GetForegroundWindow(), buf, 256)
    return buf.value


def foreground_shown():
    """Окно впереди действительно видно: не свёрнуто, не спрятано системой, не крошечное."""
    hwnd = user32.GetForegroundWindow()
    if not hwnd or not user32.IsWindowVisible(hwnd) or user32.IsIconic(hwnd):
        return False
    cloak = wt.DWORD(0)
    ctypes.windll.dwmapi.DwmGetWindowAttribute(wt.HWND(hwnd), 14, ctypes.byref(cloak), 4)
    if cloak.value:
        return False
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.right - r.left > 50 and r.bottom - r.top > 50


def foreground():
    """Чем занят пользователь: 'desktop', 'window', 'fullscreen' или None (панель задач — не считается)."""
    hwnd = user32.GetForegroundWindow()
    if not hwnd:
        return "desktop"
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(hwnd, buf, 256)
    if buf.value in DESKTOP_CLASSES:
        return "desktop"
    if buf.value in SHELL_CLASSES:
        return None
    if overlay_window(hwnd):  # прозрачный оверлей (NVIDIA, Discord, Steam) — не окно и не игра
        return None
    pid = wt.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    if pid.value == os.getpid():  # наш виджет или меню — как стол; окно каталога — обычное окно
        buf2 = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, buf2, 256)
        return "window" if buf2.value == tr("Виджеты") else "desktop"
    win, monitor = window_rect(hwnd)
    if win != monitor:
        return "window"
    # во весь монитор, но сквозь него кликают (прозрачный оверлей записи, FPS-счётчика) — это не игра
    ex = user32.GetWindowLongW(hwnd, -20)  # GWL_EXSTYLE
    if ex & 0x20 and ex & 0x80000:  # WS_EX_TRANSPARENT + WS_EX_LAYERED
        return None
    return "fullscreen"


def _grab_parts(x, y, w, h, parts):
    """Один BitBlt куска экрана (x, y, w, h — физ. пиксели); parts — [((x0, y0, x1, y1), fn), ...]:
    каждому куску внутри снимка — своя обработка fn(BGRA-вид (h, w, 4)), пока память снимка жива.
    fn=None — кусок как RGB-массив (h, w, 3)."""
    sdc = user32.GetDC(None)
    mdc = gdi32.CreateCompatibleDC(sdc)
    bmi = _BMI(ctypes.sizeof(_BMI), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        gdi32.BitBlt(mdc, 0, 0, w, h, sdc, x, y, 0x00CC0020)  # SRCCOPY
        buf = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (h, w, 4))
        out = []
        for (x0, y0, x1, y1), fn in parts:
            view = buf[y0 - y:y1 - y, x0 - x:x1 - x]
            out.append(fn(view) if fn else view[..., 2::-1].copy())  # копия: память снимка ниже освобождаем
        return out
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(None, sdc)


def _grab(x, y, w, h):
    """Кусок экрана (физ. пиксели) -> массив (h, w, 3) RGB."""
    return _grab_parts(x, y, w, h, [((x, y, x + w, y + h), None)])[0]


def _shrink(bgra, w, h):
    """BGRA-кусок снимка -> RGB (h, w, 3) уменьшенный силами Qt (сглаженно), без перевода в RGB целиком:
    в памяти Windows BGRA — это QImage.Format_RGB32 как есть."""
    a = np.ascontiguousarray(bgra)
    img = QImage(a.data, a.shape[1], a.shape[0], a.shape[1] * 4, QImage.Format_RGB32)
    img = img.scaled(w, h, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
    out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
    return out.reshape(h, img.bytesPerLine())[:, :w * 3].reshape(h, w, 3).copy()


def small_size(W, H):
    """Размер уменьшенной копии, в которой стекло размывается и красится (W, H — кусок с запасом PAD)."""
    return W // BLUR_SCALE, H // BLUR_SCALE


# Цена BitBlt с экрана (замер, 1080p, Windows 11): ~5 мс на сам вызов (DWM отдаёт кадр) + ~6.5 мс
# на каждый миллион пикселей. Отсюда выбор: один общий снимок или по снимку на карточку.
BLT_CALL_MS = 5.0
BLT_MPX_MS = 6.5


def capture_rect(win, inset, w, h, dpr):
    """Где на экране (физ. пиксели) лежит то, что под карточкой, с запасом PAD."""
    W, H = w + 2 * PAD, h + 2 * PAD
    return (win[0] + round((inset - PAD) * dpr), win[1] + round((inset - PAD) * dpr),
            round(W * dpr), round(H * dpr), W, H)


def capture_many(monitor, rects):
    """Несколько кусков экрана одного монитора -> для каждого уменьшенная копия (см. small_size), из неё
    render и считает стекло: полный размер стеклу не нужен (размывает в 4 раза меньшей), а на переводе
    и хранении полного снимка уходило больше, чем на всё стекло. Одним общим снимком или каждый своим —
    что дешевле по цене BitBlt (сам вызов дорогой, но и лишние пиксели между карточками не бесплатны)."""
    clipped = []
    for x, y, pw, ph, W, H in rects:
        c = (max(x, monitor[0]), max(y, monitor[1]), min(x + pw, monitor[2]), min(y + ph, monitor[3]))
        clipped.append(c if c[0] < c[2] and c[1] < c[3] else None)
    jobs = []
    for (x, y, pw, ph, W, H), c in zip(rects, clipped):
        if c is None:
            continue
        pads = ((c[1] - y, y + ph - c[3]), (c[0] - x, x + pw - c[2]), (0, 0))

        def fn(view, pads=pads, size=small_size(W, H)):
            if any(a or b for a, b in pads):  # край карточки за экраном — дорисовать краевыми пикселями
                view = np.pad(view, pads, mode="edge")
            return _shrink(view, *size)
        jobs.append((c, fn))
    if not jobs:
        return [None] * len(rects)
    live = [c for c, _ in jobs]
    ux0, uy0 = min(c[0] for c in live), min(c[1] for c in live)
    ux1, uy1 = max(c[2] for c in live), max(c[3] for c in live)
    cost = lambda area: BLT_CALL_MS + BLT_MPX_MS * area / 1e6
    if cost((ux1 - ux0) * (uy1 - uy0)) <= sum(cost((c[2] - c[0]) * (c[3] - c[1])) for c in live):
        shots = iter(_grab_parts(ux0, uy0, ux1 - ux0, uy1 - uy0, jobs))
    else:
        shots = iter(_grab_parts(c[0], c[1], c[2] - c[0], c[3] - c[1], [(c, fn)])[0] for c, fn in jobs)
    return [None if c is None else next(shots) for c in clipped]


def capture(win, monitor, inset, w, h, dpr, wpe=False):
    """Что под одной карточкой, с запасом PAD; размер в логических пикселях."""
    rect = capture_rect(win, inset, w, h, dpr)
    return (capture_many_wpe if wpe else capture_many)(monitor, [rect])[0]


# ---------- кадр Wallpaper Engine («видно в стримах») ----------
# Окно, которое видно Discord и OBS, не может снимать экран под собой (снимет само себя). Но живые обои рисует
# отдельное окно Wallpaper Engine (WPEVideoWallpaper и т. п.) — с его собственного DC кадр снимается напрямую,
# наших окон в нём нет (проверено 26.11.2026: BitBlt и PrintWindow дают кадр видео обоих мониторов).

_WPE = {"at": 0.0, "wins": []}


def wpe_windows():
    """[(hwnd, (l, t, r, b))] — видимые большие окна процесса живых обоев (физ. пиксели); раз в 2 с заново."""
    now = time.monotonic()
    if now - _WPE["at"] < 2.0:
        return _WPE["wins"]
    _WPE["at"] = now
    pids = {p.pid for p in psutil.process_iter(["name"])
            if (p.info["name"] or "").lower() in ("wallpaper32.exe", "wallpaper64.exe")}
    out = []
    if pids:
        pid = wt.DWORD()

        def add(h):
            user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
            if pid.value in pids and user32.IsWindowVisible(h):
                r = wt.RECT()
                user32.GetWindowRect(h, ctypes.byref(r))
                if r.right - r.left >= 320 and r.bottom - r.top >= 200:
                    out.append((h, (r.left, r.top, r.right, r.bottom)))

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def child(h, _):
            add(h)
            return True

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def top(h, _):
            add(h)
            user32.EnumChildWindows(h, child, 0)
            return True
        user32.EnumWindows(top, 0)
    _WPE["wins"] = out
    return out


def _grab_window(hwnd, x, y, w, h):
    """Кусок окна hwnd (x, y — от его левого верхнего угла, физ. пиксели) -> BGRA (h, w, 4) копия или None."""
    wdc = user32.GetDC(hwnd)
    if not wdc:
        return None
    mdc = gdi32.CreateCompatibleDC(wdc)
    bmi = _BMI(ctypes.sizeof(_BMI), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        if not gdi32.BitBlt(mdc, 0, 0, w, h, wdc, x, y, 0x00CC0020):  # SRCCOPY
            return None
        return np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (h, w, 4)).copy()
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(hwnd, wdc)


_DESK = {"at": 0.0, "arr": None, "org": (0, 0), "dib": None}
_DESK_LOCK = threading.Lock()
_VP = ctypes.c_void_p
DESK_MAX_AGE = 0.06  # с: один кадр стола на всех (меньше такта в 0.1 с — иначе каждый второй кадр повтор); main ставит 0.02 при «Повышенном обновлении»


def _desk_frame():
    """Кадр окна рабочего стола (Progman: живые обои + ярлыки, наших окон в нём нет) -> (BGRA-вид, (left, top)).
    Обои-сцену Wallpaper Engine рисует DirectX: с DC её окна кадр чёрный, а PrintWindow всего Progman с
    PW_RENDERFULLCONTENT отдаёт настоящую картинку (проверено 03.12.2026). Дорого (~27 мс на два монитора),
    поэтому один кадр на всех за DESK_MAX_AGE, в одной и той же картинке (без копии в 19 МБ). Звать под _DESK_LOCK."""
    now = time.monotonic()
    if _DESK["arr"] is not None and now - _DESK["at"] < DESK_MAX_AGE:
        return _DESK["arr"], _DESK["org"]
    prog = user32.FindWindowW("Progman", None)
    if not prog:
        return None, (0, 0)
    r = wt.RECT()
    user32.GetWindowRect(prog, ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    if w <= 0 or h <= 0:
        return None, (0, 0)
    dib = _DESK["dib"]
    if dib is None or dib[0] != (w, h):
        if dib is not None:
            gdi32.SelectObject(dib[1], dib[3])
            gdi32.DeleteObject(dib[2])
            gdi32.DeleteDC(dib[1])
        sdc = user32.GetDC(None)
        mdc = gdi32.CreateCompatibleDC(sdc)
        user32.ReleaseDC(None, sdc)
        bmi = _BMI(ctypes.sizeof(_BMI), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
        bits = ctypes.c_void_p()
        bmp = gdi32.CreateDIBSection(mdc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
        old = gdi32.SelectObject(mdc, bmp)
        view = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), (h, w, 4))
        dib = _DESK["dib"] = ((w, h), mdc, bmp, old, view)
    pw_ = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, _VP, wt.UINT)(("PrintWindow", user32))
    if not pw_(prog, _VP(dib[1]), 2):
        return None, (0, 0)
    _DESK.update(at=time.monotonic(), arr=dib[4], org=(r.left, r.top))  # «свежесть» — с конца снимка
    return dib[4], (r.left, r.top)


def desk_part(x, y, w, h, clip=None):
    """Кусок кадра рабочего стола (физ. пиксели экрана) -> BGRA (h, w, 4) копия или None. clip — монитор
    (l, t, r, b): за его краем — крайние пиксели, а не соседний монитор (кадр общий на оба, и у виджета у стыка
    в кромке стекла была картинка с другого экрана, 03.12.2026)."""
    with _DESK_LOCK:
        arr, (ox, oy) = _desk_frame()
        if arr is None:
            return None
        H, W = arr.shape[:2]
        x0, y0, x1, y1 = max(0, x - ox), max(0, y - oy), min(W, x + w - ox), min(H, y + h - oy)
        if clip is not None:
            x0, y0 = max(x0, clip[0] - ox), max(y0, clip[1] - oy)
            x1, y1 = min(x1, clip[2] - ox), min(y1, clip[3] - oy)
        if x0 >= x1 or y0 >= y1:
            return None
        part = np.array(arr[y0:y1, x0:x1])
    pads = ((y0 - (y - oy), (y + h - oy) - y1), (x0 - (x - ox), (x + w - ox) - x1), (0, 0))
    if any(a or z for a, z in pads):
        part = np.pad(part, pads, mode="edge")
    return np.ascontiguousarray(part)


def capture_many_wpe(monitor, rects):
    """Как capture_many, но кадр берётся из окна Wallpaper Engine, а не с экрана. Нет окна — None (тогда обои)."""
    wins = wpe_windows()
    out = []
    for x, y, pw, ph, W, H in rects:
        cx, cy = x + pw // 2, y + ph // 2
        hit = next(((h, r) for h, r in wins if r[0] <= cx < r[2] and r[1] <= cy < r[3]), None)
        if hit is None:
            out.append(None)
            continue
        h, (l, t, rr, b) = hit
        # обои-сцены (окно WPEDesktopDX11Window) рисует DirectX — с DC окна кадр приходит чёрным (BitBlt и
        # PrintWindow, проверено 01.12.2026). Недавно было чёрным — окно не снимаем (лишний снимок на каждый
        # виджет каждый кадр съедал ~16% времени и душил «Повышенное обновление»), раз в 2 с — проверяем снова
        dark = time.monotonic() - WPE_DARK["seen"] < 2.0
        bgra = None
        if not dark:
            c = (max(x, l), max(y, t), min(x + pw, rr), min(y + ph, b))
            bgra = _grab_window(h, c[0] - l, c[1] - t, c[2] - c[0], c[3] - c[1])
            if bgra is not None and int(bgra[::7, ::7, :3].max()) < 6:
                WPE_DARK["seen"] = time.monotonic()
                dark, bgra = True, None
            elif bgra is not None:
                pads = ((c[1] - y, y + ph - c[3]), (c[0] - x, x + pw - c[2]), (0, 0))
                if any(a or z for a, z in pads):
                    bgra = np.pad(bgra, pads, mode="edge")
        if dark:
            # окно рабочего стола целиком (PrintWindow с PW_RENDERFULLCONTENT) рисует и сцену — живой кадр
            bgra = desk_part(x, y, pw, ph, monitor)
            if bgra is not None and int(bgra[::7, ::7, :3].max()) < 6:
                bgra = None
            if bgra is None:
                DESK_FAIL["seen"] = time.monotonic()  # и так не вышло — чистый кадр стола (core.Activity.clean_frame)
        if bgra is None:
            out.append(None)
            continue
        out.append(_shrink(bgra, *small_size(W, H)))
    return out


# ---------- обои ----------

def _wallpaper_path():
    buf = ctypes.create_unicode_buffer(520)
    user32.SystemParametersInfoW(0x73, 520, buf, 0)  # SPI_GETDESKWALLPAPER
    path = buf.value
    if path and os.path.exists(path):
        return path
    cached = os.path.expandvars(r"%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper")
    return cached if os.path.exists(cached) else ""


def _reg(key, name, default):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return default


def to_array(img):
    img = img.convertToFormat(QImage.Format_RGBA8888)
    arr = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
    return arr.reshape(img.height(), img.bytesPerLine() // 4, 4)[:, :img.width(), :3].copy()


def to_image(rgba):
    """RGBA-массив -> QImage сразу в «родном» формате Qt (premultiplied): иначе Qt переводит картинку
    при каждой перерисовке (у часов с плавной стрелкой — 30 раз в секунду)."""
    rgba = np.ascontiguousarray(rgba)
    h, w = rgba.shape[:2]
    return QImage(rgba.data, w, h, w * 4, QImage.Format_RGBA8888).convertToFormat(QImage.Format_ARGB32_Premultiplied)


class Wallpaper:
    """Обои, разложенные по экрану так же, как у Windows (заполнение/вписать/растянуть)."""

    def __init__(self):
        self.key = None
        self.screens = {}

    def changed(self):
        path = _wallpaper_path()
        mtime = os.path.getmtime(path) if path else 0
        key = (path, mtime, _reg(r"Control Panel\Desktop", "WallpaperStyle", "10"))
        if key != self.key:
            self.key = key
            self.screens = {}
            return True
        return False

    def for_screen(self, w, h):
        if self.key is None:
            self.changed()
        if (w, h) not in self.screens:
            self.screens[(w, h)] = self._build(w, h)
        return self.screens[(w, h)]

    def _build(self, w, h):
        path, _, style = self.key
        img = QImage(path) if path else QImage()
        if img.isNull():
            r, g, b = (int(v) for v in _reg(r"Control Panel\Colors", "Background", "0 90 160").split())
            return np.full((h, w, 3), (r, g, b), np.uint8)
        style = str(style)
        if style == "2":  # растянуть
            img = img.scaled(w, h, Qt.IgnoreAspectRatio, Qt.SmoothTransformation)
        elif style == "6":  # вписать
            img = img.scaled(w, h, Qt.KeepAspectRatio, Qt.SmoothTransformation)
        else:  # заполнить (и всё остальное)
            img = img.scaled(w, h, Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
        arr = to_array(img)
        out = np.zeros((h, w, 3), np.uint8)
        ih, iw = arr.shape[:2]
        sy, sx = max(0, (ih - h) // 2), max(0, (iw - w) // 2)
        dy, dx = max(0, (h - ih) // 2), max(0, (w - iw) // 2)
        ch, cw = min(h, ih), min(w, iw)
        out[dy:dy + ch, dx:dx + cw] = arr[sy:sy + ch, sx:sx + cw]
        return out


wallpaper = Wallpaper()


_WPE_CFG = {"key": None, "files": {}, "at": 0.0, "exe": None}
WPE_DARK = {"seen": 0.0}  # когда кадр из окна живых обоев последний раз пришёл чёрным (сцена на DirectX)
DESK_FAIL = {"seen": 0.0}  # когда и снимок окна рабочего стола не дал кадра
# Чистые кадры стола без наших окон (номер монитора -> (RGB в логических пикселях, когда снят, превью обоев)):
# виджеты на долю секунды прячутся от снимков, кадр снимается целиком. Превью у Wallpaper Engine — только
# середина экрана, и у крайних виджетов под стеклом был ровный цвет вместо обоев (01.12.2026)
CLEAN = {}


def desktop_clear(rect):
    """На мониторе rect (l, t, r, b, физ. пиксели) не видно чужих окон — только рабочий стол (и наши окна).
    Иначе чистый кадр снял бы игру или браузер вместо обоев. Мелочь (меньше 3% экрана) и окна-панели не в счёт."""
    l, t, r, b = rect
    area = max(1, (r - l) * (b - t))
    me = os.getpid()
    pid = wt.DWORD()
    cls = ctypes.create_unicode_buffer(64)
    busy = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(h, _):
        if not user32.IsWindowVisible(h) or user32.IsIconic(h):
            return True
        user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value == me:
            return True
        user32.GetClassNameW(h, cls, 64)
        if cls.value in DESKTOP_CLASSES or cls.value in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd") \
                or cls.value.startswith("WPEDesktop"):
            return True
        if user32.GetWindowLongW(h, -20) & 0x80:  # WS_EX_TOOLWINDOW — остров, всплывашки
            return True
        cloak = wt.DWORD()
        _dwm.DwmGetWindowAttribute(wt.HWND(h), 14, ctypes.byref(cloak), 4)
        if cloak.value:
            return True
        wr = wt.RECT()
        user32.GetWindowRect(h, ctypes.byref(wr))
        iw = min(r, wr.right) - max(l, wr.left)
        ih = min(b, wr.bottom) - max(t, wr.top)
        if iw > 0 and ih > 0 and iw * ih > 0.03 * area:
            busy.append(h)
            return False
        return True
    user32.EnumWindows(each, 0)
    return not busy


def wpe_preview(index):
    """Картинка-превью живых обоев Wallpaper Engine на мониторе index (из его config.json) — путь или ''.
    Нужна, когда кадр из окна живых обоев не снимается (сцены на DirectX): стекло хотя бы в цветах обоев."""
    try:
        now = time.monotonic()
        if now - _WPE_CFG["at"] > 5.0:  # процессы перебираем не чаще раза в 5 с
            _WPE_CFG["at"] = now
            _WPE_CFG["exe"] = next((p.info["exe"] for p in psutil.process_iter(["name", "exe"])
                                    if (p.info["name"] or "").lower() in ("wallpaper32.exe", "wallpaper64.exe")
                                    and p.info["exe"]), None)
        exe = _WPE_CFG["exe"]
        if not exe:
            return ""
        cfg = os.path.join(os.path.dirname(exe), "config.json")
        key = (cfg, os.path.getmtime(cfg))
        if key != _WPE_CFG["key"]:
            _WPE_CFG["key"], _WPE_CFG["files"], _WPE_CFG["fps"] = key, {}, None
            with open(cfg, encoding="utf-8") as f:
                data = json.load(f)
            for user in data.values():
                fps = user.get("general", {}).get("user", {}).get("fps") if isinstance(user, dict) else None
                if isinstance(fps, (int, float)) and fps > 0:
                    _WPE_CFG["fps"] = fps
                sel = user.get("general", {}).get("wallpaperconfig", {}).get("selectedwallpapers", {}) \
                    if isinstance(user, dict) else {}
                for mon, v in sel.items():
                    folder = os.path.dirname(v.get("file", "")) if isinstance(v, dict) else ""
                    proj = os.path.join(folder, "project.json")
                    if folder and os.path.exists(proj):
                        with open(proj, encoding="utf-8") as f:
                            prev = json.load(f).get("preview")
                        if prev and os.path.exists(os.path.join(folder, prev)):
                            _WPE_CFG["files"][mon] = os.path.join(folder, prev)
        files = _WPE_CFG["files"]
        return files.get(f"Monitor{index}") or next(iter(files.values()), "")
    except Exception:
        return ""


def wpe_fps():
    """Ограничение кадров в настройках Wallpaper Engine (30, 60…) или None. Чаще снимать экран под стеклом
    смысла нет — обои между их кадрами не меняются, а снимок и сравнение стоят процессора."""
    now = time.monotonic()
    if now - _WPE_CFG.get("fps_at", -1e9) > 2.0:  # зовут на каждый снимок каждого виджета — файл смотрим раз в 2 с
        _WPE_CFG["fps_at"] = now
        wpe_preview(0)  # перечитать config.json, если он поменялся
    return _WPE_CFG.get("fps") if _WPE_CFG.get("exe") else None


class WpePreview(Wallpaper):
    """Превью живых обоев, разложенное на экран как «заполнить»."""

    def __init__(self, path):
        super().__init__()
        self.key = (path, 0, "10")

    def _build(self, w, h):
        """Превью у Wallpaper Engine — квадрат, вырезанный из середины кадра (200×200; проверено 01.12.2026:
        фонари на превью стоят ровно там, где в средней части экрана высотой с экран). Растянутый на весь экран,
        он сдвигал свет (тёплые фонари попадали туда, где на экране синий снег). Поэтому квадрат — в середину
        экрана, а по бокам — его крайние столбцы. Не квадратное превью — как обычные обои («заполнить»)."""
        img = QImage(self.key[0])
        if img.isNull() or abs(img.width() / max(1, img.height()) - 1) > 0.05 or w <= h:
            return super()._build(w, h)
        sq = to_array(img.scaled(h, h, Qt.IgnoreAspectRatio, Qt.SmoothTransformation))
        left = (w - h) // 2
        out = np.empty((h, w, 3), np.uint8)
        out[:, left:left + h] = sq
        k = max(1, h // 25)  # сбоку — средний цвет полосы у края, сглаженный по высоте (без полос-протяжек)
        for part, cols in ((slice(0, left), sq[:, :max(2, h // 12)]), (slice(left + h, w), sq[:, -max(2, h // 12):])):
            col = cols.astype(np.float32).mean(axis=1)
            pad = np.concatenate([np.repeat(col[:1], k, 0), col, np.repeat(col[-1:], k, 0)])
            c = np.cumsum(np.concatenate([np.zeros((1, 3), np.float32), pad]), axis=0)
            col = (c[2 * k:] - c[:-2 * k])[:h] / (2 * k)
            out[:, part] = col[:, None, :].astype(np.uint8)
        return out


_wpe_prev = {}


def from_wallpaper(screen_geo, card, index=None):
    """Кусок обоев под карточкой с запасом PAD (логические пиксели, QRect). index — номер монитора: если
    запущены живые обои, берём превью их обоев на этом мониторе (иначе стекло было бы в цветах обоев Windows,
    которых под живыми не видно)."""
    clean = CLEAN.get(index) if index is not None else None
    if clean is not None and clean[0].shape[:2] == (screen_geo.height(), screen_geo.width()):
        arr = clean[0]
        return _crop(arr, card.x() - screen_geo.x() - PAD, card.y() - screen_geo.y() - PAD,
                     card.width() + 2 * PAD, card.height() + 2 * PAD)
    path = wpe_preview(index) if index is not None and live_wallpaper_running() else ""
    if path:
        if path not in _wpe_prev:
            _wpe_prev.clear()
            _wpe_prev[path] = WpePreview(path)
        arr = _wpe_prev[path].for_screen(screen_geo.width(), screen_geo.height())
    else:
        arr = wallpaper.for_screen(screen_geo.width(), screen_geo.height())
    return _crop(arr, card.x() - screen_geo.x() - PAD, card.y() - screen_geo.y() - PAD,
                 card.width() + 2 * PAD, card.height() + 2 * PAD)


def _crop(arr, x, y, w, h):
    H, W = arr.shape[:2]
    x0, y0, x1, y1 = max(x, 0), max(y, 0), min(x + w, W), min(y + h, H)
    if x0 >= x1 or y0 >= y1:
        return np.full((h, w, 3), arr.mean(axis=(0, 1)), np.uint8)
    part = arr[y0:y1, x0:x1]
    return np.pad(part, ((y0 - y, y + h - y1), (x0 - x, x + w - x1), (0, 0)), mode="edge")


# ---------- математика ----------

def _box(a, r, axis):
    n = a.shape[axis]
    # края — копии крайнего ряда (как np.pad mode="edge"), но без np.pad: на маленьких картинках он медленный
    first = np.take(a, [0], axis=axis)
    last = np.take(a, [n - 1], axis=axis)
    c = np.cumsum(np.concatenate([np.repeat(first, r + 1, axis=axis), a, np.repeat(last, r, axis=axis)],
                                 axis=axis), axis=axis)
    # срезы, а не np.take по списку индексов: то же самое без лишних копий (размытие стало в ~2 раза быстрее)
    hi = [slice(None)] * a.ndim
    lo = [slice(None)] * a.ndim
    hi[axis], lo[axis] = slice(2 * r + 1, 2 * r + 1 + n), slice(0, n)
    return (c[tuple(hi)] - c[tuple(lo)]) / (2 * r + 1)


def blur(a, r):
    for _ in range(3):  # три box-размытия ≈ гаусс
        a = _box(_box(a, r, 0), r, 1)
    return a


def rounded_sdf(w, h, radius, ox=0.0, oy=0.0):
    """Расстояние до края скруглённого прямоугольника: <0 внутри, >0 снаружи."""
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    px = np.abs(x + 0.5 - ox - w / 2) - (w / 2 - radius)
    py = np.abs(y + 0.5 - oy - h / 2) - (h / 2 - radius)
    outside = np.hypot(np.maximum(px, 0), np.maximum(py, 0))
    return outside + np.minimum(np.maximum(px, py), 0) - radius


@lru_cache(maxsize=16)
def _geometry(w, h, radius):
    """Всё, что зависит только от размера: полоса у края, откуда её пиксели берут цвет
    (с преломлением), маска скругления."""
    sdf = rounded_sdf(w, h, radius)
    gy, gx = np.gradient(sdf)
    norm = np.hypot(gx, gy) + 1e-6
    nx, ny = gx / norm, gy / norm
    t = np.clip(1 + sdf / EDGE, 0, 1) ** 2
    band = np.flatnonzero((t > 0) & (sdf < 1))  # линза у края; середину копируем как есть
    Wb = (w + 2 * PAD) // BLUR_SCALE * BLUR_SCALE  # размер увеличенной копии
    Hb = (h + 2 * PAD) // BLUR_SCALE * BLUR_SCALE
    y, x = np.divmod(band, w)
    tb, nxb, nyb = t.ravel()[band], nx.ravel()[band], ny.ravel()[band]
    taps = []
    # у каждого цвета своя сила преломления — лёгкая радуга по краю
    for k in (1.12, 1.0, 0.88):
        sx = np.clip(np.rint(x + PAD + nxb * tb * REFRACT * k), 0, Wb - 1).astype(np.int32)
        sy = np.clip(np.rint(y + PAD + nyb * tb * REFRACT * k), 0, Hb - 1).astype(np.int32)
        taps.append(sy * Wb + sx)
    alpha = (np.clip(0.5 - sdf, 0, 1) * 255).astype(np.uint8)
    light = {dark: _lighting(sdf, nx, ny, h, dark).ravel() for dark in (False, True)}
    return band, taps, light, alpha, Wb, Hb


def _lighting(sdf, nx, ny, h, dark):
    """Свет в толще акрила (прибавка к яркости, 0..255), как у ColorOS 17:
    светлый — сверху чуть темнее, книзу светлеет, самый яркий край снизу (свет собирается
    в кромке); тёмный — светлее сверху; по краю мягкая светлая кромка."""
    yn = (np.arange(h, dtype=np.float32)[:, None] + 0.5) / h
    rim = np.clip(1 + sdf / 7, 0, 1) ** 1.5           # узкая кромка ~7 px
    inner = np.clip(1 + sdf / 22, 0, 1) - rim          # полоса под кромкой
    down, up = np.maximum(ny, 0), np.maximum(-ny, 0)  # край смотрит вниз / вверх
    if dark:
        # как в шторке ColorOS: блик в верхней трети, тонкая светлая кромка (ярче сверху и снизу)
        # и мягкий отсвет под ней
        v = 12 * np.clip(1 - yn / 0.35, 0, 1) ** 2
        line = np.clip(1 + sdf / 2.5, 0, 1)
        edge = line * 30 * (0.45 + 0.55 * up + 0.5 * down) + np.clip(1 + sdf / 10, 0, 1) ** 2 * 9
        shade = 0
    else:
        v = 24 * np.clip((yn - 0.45) / 0.55, 0, 1) ** 2
        glow = np.clip(1 + sdf / 16, 0, 1) ** 2 * 46 * down        # низ кромки светится
        dim = np.clip(1 + sdf / 12, 0, 1) * 12 * (1 - down)         # верх и бока — видна толщина, чуть серее
        edge, shade = glow - dim, -inner * 6 * np.maximum(nx, 0)
    return np.rint(v + edge + shade).astype(np.int16)


def _resize(arr, w, h):
    """RGB-массив -> другой размер силами Qt (сглаженно). arr жив, пока Qt читает его память."""
    arr = np.ascontiguousarray(arr)
    img = QImage(arr.data, arr.shape[1], arr.shape[0], arr.shape[1] * 3, QImage.Format_RGB888)
    img = img.scaled(w, h, Qt.IgnoreAspectRatio, Qt.SmoothTransformation).convertToFormat(QImage.Format_RGB888)
    out = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
    return out.reshape(h, img.bytesPerLine())[:, :w * 3].reshape(h, w, 3).copy()


# ---------- стекло ----------

HAZE_MIN = -50  # замутнение ниже нуля: дымки уже нет — убираем и приглушение цветов


def juice(haze):
    """Замутнение в минусе -> насколько сочнее цвета под стеклом: 0 (при 0 и выше) .. 1 (при HAZE_MIN)."""
    if haze is None or haze >= 0:
        return 0.0
    return min(1.0, haze / HAZE_MIN)


def haze_amount(haze, dark):
    """Замутнение (настройка 0..100, 50 — как было) -> доля серой (тёмное) или молочной (светлое) подмеси."""
    if haze is None:
        return FROST if dark else MILK
    t = max(0, min(100, haze)) / 100
    # 50 — как стекло в шторке ColorOS (тёмное: ~0.4 тёмной дымки, светлое: ~0.7 молочной), 100 — почти сплошная
    return 0.95 * t ** 0.9 if dark else 0.97 * t ** 0.5


TO_LIGHT, TO_DARK = 0.40, 0.34  # яркость фона: светлее — светлая тема, темнее — тёмная (между — как была)


def theme_for(lum, prev=None):
    """Тёмная ли тема над фоном яркости lum. Светлое (розовое закатное небо ~0.4) — уже светлая тема.
    Между порогами тема не меняется — иначе над пограничным местом живые обои дёргали бы её туда-сюда.
    prev — прошлая тема или функция prev(lum), которая её выбирает."""
    if callable(prev):
        prev = prev(lum)
    if prev is True:
        return lum < TO_LIGHT
    if prev is False:
        return lum < TO_DARK
    return lum < (TO_LIGHT + TO_DARK) / 2


# Стекло на Rust (rust_glass -> liquid_glass.*.pyd рядом с программой): те же формулы, в ~3 раза быстрее
# и без GIL. Нет файла, не загрузился или упал — считаем как раньше, на numpy (и пишем в журнал почему).
# LIQUID_NO_RUST=1 — всегда numpy (сравнить).
try:
    if os.environ.get("LIQUID_NO_RUST"):
        raise ImportError("LIQUID_NO_RUST")
    import liquid_glass as _rust
except Exception as _rust_err:  # noqa: F841 — причина пишется в журнал при первом стекле
    _rust = None
    _rust_why = f"{type(_rust_err).__name__}: {_rust_err}"
else:
    _rust_why = None
_rust_told = False


BLUR_MAX_R = 10.0  # радиус размытия (в уменьшенной копии) у ползунка на 10 — как в 0.4.4


def blur_radius(v):
    """Ползунок «Размытие» 0..10 -> радиус, как в 0.4.4 (ползунок = радиус; дробный — плавно между соседними).
    26.11.2026 ставили кривую (10 — прежние 6): стекло по умолчанию стало почти прозрачным, и тестер сказал
    «размытие не работает» — вернули как было (28.11.2026)."""
    v = BLUR if v is None else max(0.0, min(10.0, float(v)))
    return BLUR_MAX_R * v / 10


def _blur_frac(fn, small, r):
    """Размытие с дробным радиусом: два целых соседних и смесь между ними. fn(small, r_int) -> (float-массив, яркость)."""
    lo = int(r)
    f = r - lo
    a, lum = fn(small, lo)
    if f < 0.02:
        return a, lum
    b, lum_b = fn(small, lo + 1)
    return a * (1 - f) + b * f, lum * (1 - f) + lum_b * f


# Страховка читаемости (26.11.2026, проверка 1809 вариантов: фоны × темы × настройки). Тема оформления красит
# стекло своим оттенком (Закат — персиковый, Сакура — розовый), изморозь с малой заливкой пропускает фон — и над
# светлыми обоями белый текст тонул в светлом стекле, над тёмными — тёмный в тёмном. После расчёта стекло меряет
# контраст с цветом текста темы и, если мало, плотнеет (изморозь) и мягко темнеет / светлеет — ровно настолько,
# чтобы текст читался (контраст ≥ READ_CONTRAST у 90% места под текстом). Где и так читается — не трогает.
READ_CONTRAST = 3.5
_FG_LUM = {True: 0.92, False: 0.0123}  # яркость текста темы: #f5f6fb / #1b1c22


def _lin(v):
    return v * v * (0.55 + 0.45 * v)  # ≈ (v)^2.2 без степени — быстро


def _lum(rgb):
    lin = _lin(rgb)
    return lin[..., 0] * 0.2126 + lin[..., 1] * 0.7152 + lin[..., 2] * 0.0722


def _pct(v, q):
    """Перцентиль q (0..100) без интерполяции — через partition: в разы быстрее np.percentile на сотнях точек,
    а для страховки читаемости разница в долю точки не важна."""
    flat = v.ravel()
    k = min(len(flat) - 1, max(0, int(round(q / 100 * (len(flat) - 1)))))
    return float(np.partition(flat, k)[k])


def _readable(rgba, dark, under=None, memo=None):
    """rgba (h, w, 4) uint8 — стекло; under — уменьшенный снимок того, что под ним (RGB, с полем PAD) или None.
    Плотность (альфу) меняет в rgba на месте; насколько притемнить / высветлить цвет — возвращает (0..1), это
    делает Qt уже в готовой картинке (pull_color): поэлементная таблица по трём каналам стоила ~1 мс на кадр.
    memo — словарь виджета: прошлая поправка. С «Повышенным обновлением» стекло считается на каждый кадр обоев,
    фон между кадрами почти тот же — прошлую поправку проверяем одним замером вместо поиска (~12 замеров)."""
    h, w = rgba.shape[:2]
    ys = np.arange(int(h * 0.12), int(h * 0.88), 6)  # каждые 6 px — стекло размыто, этого хватает
    xs = np.arange(int(w * 0.06), int(w * 0.94), 6)
    if len(ys) == 0 or len(xs) == 0:
        return 0.0
    s = rgba[ys[:, None], xs[None, :]].astype(np.float32) / 255
    c, a = s[..., :3], s[..., 3:4]
    amax = float(a.max())
    if amax < 0.02:
        return 0.0
    if under is not None and amax < 0.98:
        uh, uw = under.shape[:2]
        uy = np.clip(((ys + PAD) * uh) // (h + 2 * PAD), 0, uh - 1)
        ux = np.clip(((xs + PAD) * uw) // (w + 2 * PAD), 0, uw - 1)
        b = under[uy[:, None], ux[None, :]].astype(np.float32) / 255
    else:
        b = c  # сплошное стекло (или фон неизвестен) — видно только само стекло
    fg = _FG_LUM[dark]
    # нужная яркость стекла: тёмная тема — не ярче limit, светлая — не темнее
    limit = (fg + 0.05) / READ_CONTRAST - 0.05 if dark else READ_CONTRAST * (fg + 0.05) - 0.05
    q = 90 if dark else 10
    lb = _lum(b)

    lc = _lum(c)

    def value(k_alpha, t):
        aa = np.minimum(1.0, a * k_alpha)[..., 0]
        lcc = lc if t == 0 else _lum(c + ((0.05 if dark else 0.97) - c) * t)
        return _pct(lcc * aa + lb * (1 - aa), q)

    def bad(k_alpha, t):
        val = value(k_alpha, t)
        return val > limit if dark else val < limit

    val0 = value(1.0, 0.0)
    if not (val0 > limit if dark else val0 < limit):
        if memo is not None:
            memo.clear()
        return 0.0
    key = (dark, h, w)
    prev = memo.get("fix") if memo is not None else None
    if prev and prev[0] == key and abs(prev[1] - val0) < 0.015 and abs(prev[2] - amax) < 0.02             and not bad(prev[3], prev[4]):
        return _apply_fix(rgba, prev[3], prev[4])  # фон почти тот же — прошлая поправка ещё годится
    k_alpha = 1.0
    if amax < 0.98:  # изморозь: сперва плотнее (фон просвечивает меньше), цвет — как был
        lo, hi = 1.0, 1.0 / amax
        if bad(hi, 0.0):
            k_alpha = hi
        else:
            for _ in range(5):
                mid = (lo + hi) / 2
                lo, hi = (mid, hi) if bad(mid, 0.0) else (lo, mid)
            k_alpha = hi
    t = 0.0
    if bad(k_alpha, 0.0):  # и сплошного не хватает — темнее (светлее)
        lo, hi = 0.0, 1.0
        for _ in range(5):
            mid = (lo + hi) / 2
            lo, hi = (mid, hi) if bad(k_alpha, mid) else (lo, mid)
        t = hi
    if memo is not None:
        memo["fix"] = (key, val0, amax, k_alpha, t)
    return _apply_fix(rgba, k_alpha, t)


def _apply_fix(rgba, k_alpha, t):
    """Плотнее стекло (изморозь) — здесь; цвет — потом, в картинке (pull_color). -> t."""
    if k_alpha > 1.0:
        lut = np.clip(np.arange(256, dtype=np.float32) * k_alpha, 0, 255).astype(np.uint8)
        rgba[..., 3] = lut[rgba[..., 3]]
    return t


def pull_color(img, dark, t):
    """Цвет стекла — к почти чёрному (тёмная тема) или почти белому на долю t, альфа та же (SourceAtop)."""
    if t <= 0:
        return img
    p = QPainter(img)
    p.setCompositionMode(QPainter.CompositionMode_SourceAtop)
    v = 13 if dark else 247
    p.fillRect(img.rect(), QColor(v, v, v, max(0, min(255, round(t * 255)))))
    p.end()
    return img


def _frame_rust(blurred, small, dark, w, h, radius, fill, haze, memo):
    """Цвет акрила, увеличение, край, свет, оттенок и страховка читаемости — в Rust одним вызовом (0.4.0).
    Раньше это были 6 отдельных шагов, половина — на numpy под GIL: 4 потока стекла мешали друг другу,
    и с «Повышенным обновлением» виджеты получали ~9–21 кадр вместо 30."""
    band, taps, light, alpha, Wb, Hb = _geometry(w, h, radius)
    m, add = skins.tint_params(w, h, dark)
    key = (dark, h, w)
    fix = memo.get("fix") if memo is not None else None
    prev = fix[1:] if fix and fix[0] == key else None
    rgba, t, rec = _rust.frame(blurred, dark, float(haze_amount(haze, dark)), float(juice(haze)), Wb, Hb, w, h, PAD,
                               band, taps[0], taps[1], taps[2], light[dark], alpha.ravel(),
                               None if fill is None else float(fill), m, None if add is None else add.ravel(),
                               np.ascontiguousarray(small), prev)
    if memo is not None:
        if rec is None:
            memo.clear()
        else:
            memo["fix"] = (key,) + tuple(rec)
    return pull_color(to_image(rgba), dark, t)


def _render_rust(src, w, h, radius, theme, fill, blur_r, haze, prev):
    band, taps, light, alpha, Wb, Hb = _geometry(w, h, radius)
    Ws, Hs = Wb // BLUR_SCALE, Hb // BLUR_SCALE
    small = src if src.shape[:2] == (Hs, Ws) else _resize(src, Ws, Hs)
    blurred, lum = _blur_frac(_rust.blur_lum, small, blur_radius(blur_r))
    blurred = np.ascontiguousarray(blurred, dtype=np.float32)
    dark = theme_for(lum, prev) if theme == "auto" else theme == "dark"
    if hasattr(_rust, "frame"):  # liquid_glass 0.4.0+: весь кадр одним вызовом без GIL
        return _frame_rust(blurred, small, dark, w, h, radius, fill, haze, getattr(prev, "memo", None)), dark
    toned = _rust.tone(blurred, dark, float(haze_amount(haze, dark)), float(juice(haze)))
    big = _resize(toned, Wb, Hb)
    m, add = skins.tint_params(w, h, dark)
    rgba = _rust.finish(big, w, h, PAD, band, taps[0], taps[1], taps[2], light[dark], alpha.ravel(),
                        None if fill is None else float(fill), m, None if add is None else add.ravel())
    rgba = np.ascontiguousarray(rgba)
    t = _readable(rgba, dark, small, getattr(prev, "memo", None))
    return pull_color(to_image(rgba), dark, t), dark


def render(src, w, h, radius, theme="auto", fill=None, blur_r=None, haze=None, prev=None):
    """Картинка стекла размером с карточку + признак тёмной темы. fill (%) — плотность, как у изморози;
    не задана — стекло сплошное. blur_r — сила размытия (0..10, по умолчанию BLUR), haze — замутнение (0..100).

    Цвет считаем в маленькой (размытой) копии — она в 16 раз меньше; увеличиваем силами Qt;
    преломление — только в полосе у края. Считает Rust-модуль, без него — numpy ниже."""
    global _rust, _rust_told
    if not _rust_told:
        _rust_told = True
        if _rust is not None:
            applog.line(f"стекло: Rust-модуль liquid_glass {_rust.VERSION}")
        else:
            applog.warn(f"стекло: Rust-модуль не загрузился ({_rust_why}) — считаю на numpy")
    if _rust is not None:
        try:
            return _render_rust(src, w, h, radius, theme, fill, blur_r, haze, prev)
        except Exception as ex:
            applog.error("стекло на Rust сломалось — дальше numpy", ex, once=False)
            _rust = None
    band, taps, light, alpha, Wb, Hb = _geometry(w, h, radius)
    Ws, Hs = Wb // BLUR_SCALE, Hb // BLUR_SCALE
    # из capture_many снимок приходит уже уменьшенным (small_size); из обоев и превью — полным
    small = src if src.shape[:2] == (Hs, Ws) else _resize(src, Ws, Hs)
    under = small  # что под стеклом (до размытия) — для страховки читаемости
    small, _ = _blur_frac(lambda s, r: (blur(s, r), 0.0), small.astype(np.float32) / 255, blur_radius(blur_r))

    lum = float((small[..., 0] * 0.3 + small[..., 1] * 0.59 + small[..., 2] * 0.11).mean())
    dark = theme_for(lum, prev) if theme == "auto" else theme == "dark"
    # насыщенность как у акрила + молочный (светлый) или дымчатый (тёмный) оттенок;
    # цвета под стеклом остаются мягкими цветными пятнами
    gray = small.mean(axis=2, keepdims=True)
    k = haze_amount(haze, dark)
    vivid = juice(haze)
    if dark:
        # тёмный акрил: цвета под ним приглушены и притемнены (рыжее за стеклом — тёплый тёмно-серый, не рыжий);
        # замутнение в минусе — приглушения меньше: сочные цвета под тёмным стеклом
        small = (gray + (small - gray) * (0.5 + 0.6 * vivid)) * (0.8 + 0.15 * vivid)
        small = small * (1 - k) + np.array([0.12, 0.12, 0.14], np.float32) * k
    else:
        small = gray + (small - gray) * (1.15 + 0.35 * vivid)
        small = small * (1 - k) + np.array([0.93, 0.93, 0.95], np.float32) * k
    small = np.clip(small * 255, 0, 255).astype(np.uint8)
    big = _resize(small, Wb, Hb)

    # свет в толще акрила + преломление у края
    lit = light[dark]
    rgb = big[PAD:PAD + h, PAD:PAD + w].reshape(-1, 3).astype(np.int16)
    bigf = big.reshape(-1, 3)
    for ch, idx in enumerate(taps):
        rgb[band, ch] = bigf[idx, ch]
    rgb += lit[:, None]
    skins.tint_rgb(rgb, w, h, dark)  # оттенок темы оформления (у Liquid — нет)
    rgba = np.empty((h, w, 4), np.uint8)
    rgba[..., :3] = np.clip(rgb, 0, 255).reshape(h, w, 3)
    rgba[..., 3] = alpha if fill is None else (alpha.astype(np.float32) * fill / 100).astype(np.uint8)
    t = _readable(rgba, dark, under, getattr(prev, "memo", None))
    return pull_color(to_image(rgba), dark, t), dark


def render_flat(w, h, radius, dark, fill=None):
    """Стекло для виджета под ярлыками. Что за ним (живые обои, Wallpaper Engine) не снять — размыть нечего.
    Поэтому полупрозрачная изморозь: настоящие обои просвечивают сквозь неё цветом; свет и кромка — как у живого."""
    band, taps, light, alpha, Wb, Hb = _geometry(w, h, radius)
    rgb = np.empty((h * w, 3), np.int16)
    rgb[:] = (58, 58, 64) if dark else (232, 232, 236)
    rgb += light[dark][:, None]
    skins.tint_rgb(rgb, w, h, dark)
    rgba = np.empty((h, w, 4), np.uint8)
    rgba[..., :3] = np.clip(rgb, 0, 255).reshape(h, w, 3)
    # заливка (настройка, %): 100 — сплошная матовая плитка; не задана — своя для темы
    k = fill / 100 if fill is not None else (0.62 if dark else 0.72)
    rgba[..., 3] = (alpha.astype(np.float32) * k).astype(np.uint8)
    return to_image(rgba)


def luminance(src):
    """Средняя яркость RGB-снимка (0..1); большой (обои) — через 4 пикселя, уменьшенный — через 2."""
    src = src[::4, ::4] if src.shape[1] >= 200 else src[::2, ::2]
    m = src.reshape(-1, 3).mean(axis=0)
    return float(m[0] * 0.3 + m[1] * 0.59 + m[2] * 0.11) / 255


def wallpaper_is_dark(screen_geo, card):
    """Обычные обои — смотрим их яркость под виджетом; живые (не снять) — считаем тёмными."""
    if not _wallpaper_path():
        return True
    src = from_wallpaper(screen_geo, card).astype(np.float32) / 255
    return theme_for(float((src[..., 0] * 0.3 + src[..., 1] * 0.59 + src[..., 2] * 0.11).mean()))


# ---------- окно под ярлыками рабочего стола ----------

_WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
user32.DefWindowProcW.restype = ctypes.c_ssize_t
user32.DefWindowProcW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
user32.CreateWindowExW.restype = wt.HWND
user32.CreateWindowExW.argtypes = [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD, ctypes.c_int, ctypes.c_int,
                                   ctypes.c_int, ctypes.c_int, wt.HWND, wt.HMENU, wt.HINSTANCE, wt.LPVOID]
user32.FindWindowW.restype = wt.HWND
user32.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
user32.FindWindowExW.restype = wt.HWND
user32.FindWindowExW.argtypes = [wt.HWND, wt.HWND, wt.LPCWSTR, wt.LPCWSTR]
user32.GetParent.restype = wt.HWND
user32.GetParent.argtypes = [wt.HWND]
user32.IsWindow.argtypes = [wt.HWND]
user32.DestroyWindow.argtypes = [wt.HWND]
user32.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.UINT]
user32.UpdateLayeredWindow.argtypes = [wt.HWND, wt.HDC, ctypes.c_void_p, ctypes.c_void_p, wt.HDC,
                                       ctypes.c_void_p, wt.DWORD, ctypes.c_void_p, wt.DWORD]
user32.EnumWindows.argtypes = [ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM), wt.LPARAM]
_kernel32 = ctypes.windll.kernel32
_kernel32.GetModuleHandleW.restype = wt.HMODULE


class _WNDCLASS(ctypes.Structure):
    _fields_ = [("style", wt.UINT), ("proc", _WNDPROC), ("cls", ctypes.c_int), ("wnd", ctypes.c_int),
                ("inst", wt.HINSTANCE), ("icon", wt.HICON), ("cursor", wt.HANDLE), ("bg", wt.HBRUSH),
                ("menu", wt.LPCWSTR), ("name", wt.LPCWSTR)]


class WINDOWPOS(ctypes.Structure):
    _fields_ = [("hwnd", wt.HWND), ("hwndInsertAfter", wt.HWND), ("x", ctypes.c_int), ("y", ctypes.c_int),
                ("cx", ctypes.c_int), ("cy", ctypes.c_int), ("flags", wt.UINT)]


class _BLEND(ctypes.Structure):
    _fields_ = [("op", ctypes.c_byte), ("flags", ctypes.c_byte), ("alpha", ctypes.c_ubyte), ("fmt", ctypes.c_byte)]


_desktop = {"hwnd": None}
user32.GetWindow.restype = wt.HWND
user32.GetWindow.argtypes = [wt.HWND, wt.UINT]


def desktop_window():
    """Окно рабочего стола верхнего уровня — то, в котором ярлыки (Progman или WorkerW)."""
    # Запоминаем ненадолго и перепроверяем, что ярлыки всё ещё в этом окне: когда запускаются живые обои
    # (Wallpaper Engine, Lively), Windows до 24H2 переносит ярлыки из Progman в отдельное окно WorkerW,
    # а обои кладёт между ними. Со старым окном в памяти виджеты вставали ПОД обои — и пропадали.
    h, now = _desktop["hwnd"], time.monotonic()
    if h and now - _desktop.get("at", 0.0) < 1.0:
        return h
    _desktop["at"] = now
    if h and user32.IsWindow(h) and user32.FindWindowExW(h, None, "SHELLDLL_DefView", None):
        return h
    defview = icons_layer()
    h = None
    while defview:
        parent = user32.GetParent(defview)
        if not parent:
            h = defview
            break
        defview = parent
    _desktop["hwnd"] = h or user32.FindWindowW("Progman", None)
    return _desktop["hwnd"]


def desktop_over(hwnd):
    """Рабочий стол выше окна hwnd в стопке (его закрыл стол: Win+D, «Свернуть все»)?
    Простой клик по пустому столу стол наверх не выносит — тогда False."""
    desk = desktop_window()
    if not desk:
        return False
    x, n = user32.GetWindow(hwnd, 2), 0  # GW_HWNDNEXT — кто ниже нас
    while x and n < 5000:
        if int(x) == int(desk):
            return False  # стол под нами — всё в порядке
        x, n = user32.GetWindow(x, 2), n + 1
    return True


def above_desktop(own):
    """Куда вставить окно own, чтобы оно было прямо над рабочим столом (для SetWindowPos/WINDOWPOS):
    окно, которое сейчас над рабочим столом (мы встанем под ним); -1 — own и так прямо над ним;
    HWND_BOTTOM (1) — рабочий стол не нашёлся."""
    desk = desktop_window()
    if not desk:
        return 1
    prev = user32.GetWindow(desk, 3)  # GW_HWNDPREV — кто над рабочим столом
    if not prev:
        return 0  # рабочий стол сверху всех (так не бывает) — тогда HWND_TOP
    if int(prev) == own:
        return -1
    return int(prev)


def live_wallpaper_running():
    """Запущены живые обои (Wallpaper Engine)? Они рисуют видео поверх всего в слое обоев —
    под ярлыками тогда ничего не видно."""
    for p in psutil.process_iter(["name"]):
        if (p.info["name"] or "").lower() in ("wallpaper32.exe", "wallpaper64.exe"):
            return True
    return False


# «Видно в стримах» — «Только пока открыт OBS»: программы для стримов и записи экрана
STREAM_APPS = {"obs64.exe", "obs32.exe", "obs.exe", "streamlabs obs.exe", "streamlabs desktop.exe",
               "xsplit.core.exe", "twitchstudio.exe", "vmix.exe", "vmix64.exe"}
_STREAM = {"at": -1e9, "on": False}


def streaming_app_running(max_age=3.0):
    """Запущен OBS (Streamlabs, XSplit, Twitch Studio, vMix)? Список процессов — не чаще раза в max_age секунд."""
    now = time.monotonic()
    if now - _STREAM["at"] > max_age:
        _STREAM["at"] = now
        try:
            import psutil
            _STREAM["on"] = any((p.info["name"] or "").lower() in STREAM_APPS for p in psutil.process_iter(["name"]))
        except Exception:
            pass
    return _STREAM["on"]


def icon_list(defview):
    """Список ярлыков внутри слоя рабочего стола (лежит на весь стол)."""
    return user32.FindWindowExW(defview, None, "SysListView32", None) if defview else None


user32.AttachThreadInput.argtypes = [wt.DWORD, wt.DWORD, wt.BOOL]
user32.SetFocus.argtypes = [wt.HWND]


def icons_layer():
    """Слой ярлыков (SHELLDLL_DefView). В Windows 11 24H2+ он внутри Progman; в старых — внутри
    одного из окон верхнего уровня. Наше окно кладём в того же родителя, сразу под ним."""
    progman = user32.FindWindowW("Progman", None)
    defview = user32.FindWindowExW(progman, None, "SHELLDLL_DefView", None) if progman else None
    if defview:
        return defview
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hwnd, _):
        d = user32.FindWindowExW(hwnd, None, "SHELLDLL_DefView", None)
        if d:
            found.append(d)
            return False
        return True
    user32.EnumWindows(each, 0)
    return found[0] if found else None


class Pin:
    """Окно под ярлыками рабочего стола: как обои — окна и папки всегда выше, Win+D не прячет,
    мышь до него не доходит. Окна Qt туда не встают (не рисуются), поэтому своё простое окно WinAPI,
    в которое кладём готовую картинку виджета (UpdateLayeredWindow, с прозрачностью).
    С живыми обоями (Wallpaper Engine) не работает — проверено 2026-11-02 тремя способами: рядом с ярлыками
    и внутри окна обоев видео закрывает окно; внутри слоя ярлыков прозрачное окно рисуется поверх значков.
    Поэтому при живых обоях виджеты не вшиваем (см. DesktopWidget.place)."""

    _wc = None

    def __init__(self):
        if Pin._wc is None:
            Pin._proc = _WNDPROC(lambda h, m, w, l: user32.DefWindowProcW(h, m, w, l))
            Pin._wc = _WNDCLASS(0, Pin._proc, 0, 0, _kernel32.GetModuleHandleW(None), None, None, None, None,
                                "LiquidWidgetPin")
            user32.RegisterClassW(ctypes.byref(Pin._wc))
        self.hwnd = None
        self.size = None
        self.mdc = self.bmp = self.bits = None
        self.last = None

    def ensure(self):
        """Окно на месте? Если Проводник перезапускался — создать заново."""
        if self.hwnd and user32.IsWindow(self.hwnd):
            return True
        defview = icons_layer()
        if not defview:
            return False
        # слоистое, не активируется, мышь пропускает, не в Alt+Tab; дочернее и видимое
        self.hwnd = user32.CreateWindowExW(0x00080000 | 0x08000000 | 0x20 | 0x80, "LiquidWidgetPin", "",
                                           0x40000000 | 0x10000000, 0, 0, 1, 1, user32.GetParent(defview),
                                           None, _kernel32.GetModuleHandleW(None), None)
        if not self.hwnd:
            return False
        user32.SetWindowPos(self.hwnd, defview, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)  # сразу под ярлыками
        self.last = None
        return True

    def show(self, img, x, y):
        """Картинка виджета (QImage) в точке экрана (x, y) — физические пиксели."""
        if not self.ensure():
            return
        img = img.convertToFormat(QImage.Format_ARGB32_Premultiplied)
        w, h = img.width(), img.height()
        arr = np.frombuffer(img.constBits(), np.uint8, img.sizeInBytes())
        key = (x, y, w, h)
        if self.last is not None and self.last[0] == key and np.array_equal(self.last[1], arr):
            return  # ничего не поменялось
        self.last = (key, arr.copy())
        if self.size != (w, h):
            self._free_bitmap()
            sdc = user32.GetDC(None)
            self.mdc = gdi32.CreateCompatibleDC(sdc)
            user32.ReleaseDC(None, sdc)
            bmi = _BMI(ctypes.sizeof(_BMI), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
            self.bits = ctypes.c_void_p()
            self.bmp = gdi32.CreateDIBSection(self.mdc, ctypes.byref(bmi), 0, ctypes.byref(self.bits), None, 0)
            gdi32.SelectObject(self.mdc, self.bmp)
            self.size = (w, h)
        ctypes.memmove(self.bits, arr.ctypes.data, w * h * 4)
        parent = wt.RECT()
        user32.GetWindowRect(user32.GetParent(self.hwnd), ctypes.byref(parent))
        pos, size, src = wt.POINT(x - parent.left, y - parent.top), wt.SIZE(w, h), wt.POINT(0, 0)
        sdc = user32.GetDC(None)
        user32.UpdateLayeredWindow(self.hwnd, sdc, ctypes.byref(pos), ctypes.byref(size), self.mdc,
                                   ctypes.byref(src), 0, ctypes.byref(_BLEND(0, 0, 255, 1)), 2)  # ULW_ALPHA
        user32.ReleaseDC(None, sdc)

    def _free_bitmap(self):
        if self.bmp:
            gdi32.DeleteDC(self.mdc)  # сначала DC (в нём выбрана картинка), потом саму картинку
            gdi32.DeleteObject(self.bmp)
        self.mdc = self.bmp = self.bits = None
        self.size = None

    def destroy(self):
        if self.hwnd and user32.IsWindow(self.hwnd):
            user32.DestroyWindow(self.hwnd)
        self.hwnd = None
        self._free_bitmap()


@lru_cache(maxsize=48)
def render_shadow(w, h, radius, margin, dark):
    """Мягкая тень под карточкой (картинка размером с окно). Зависит только от размера и темы — одна на всех
    одинаковых виджетов и их копии в каталоге (считалась каждый раз заново, 5–60 мс)."""
    W, H = w + 2 * margin, h + 2 * margin
    sdf = rounded_sdf(W, H, radius, oy=6) + margin + 2
    a = blur(np.clip(0.5 - sdf, 0, 1)[..., None], 5)[..., 0]
    rgba = np.zeros((H, W, 4), np.uint8)
    rgba[..., 3] = (a * (0.22 if dark else 0.16) * 255).astype(np.uint8)
    return to_image(rgba)


THEMES = {
    False: dict(fg="#1b1c22", dim="#565a6b", field="rgba(255,255,255,110)", track="rgba(0,0,0,30)",
                card="rgba(255,255,255,95)", cardhover="rgba(255,255,255,140)",
                cardline="rgba(255,255,255,170)", bubble="rgba(255,255,255,150)",
                glow=QColor(255, 255, 255, 120)),  # свет за курсором (core: «凝光»)
    True: dict(fg="#f5f6fb", dim="#b6bbcd", field="rgba(255,255,255,24)", track="rgba(255,255,255,45)",
               card="rgba(255,255,255,20)", cardhover="rgba(255,255,255,34)",
               cardline="rgba(255,255,255,38)", bubble="rgba(255,255,255,30)",
               glow=QColor(255, 255, 255, 78)),  # было 30 — на тёмном стекле света почти не было видно
}


# каталог: плитки и кнопки внутри белых панелей — лёгкий серый (белое на белом не видно, 08.12.2026)
CATALOG_THEMES = {False: dict(THEMES[False], card="rgba(20,24,40,10)", cardhover="rgba(20,24,40,18)",
                              cardline="rgba(20,24,40,14)"),
                  True: THEMES[True]}


_SKIP_CLASSES = {"Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"}


def open_windows():
    """Где лежат открытые окна других программ (физ. пиксели, видимая часть без невидимой рамки): по ним видно,
    закрыт ли виджет хоть чем-то. Свои окна, свёрнутые, спрятанные системой (cloaked: фоновые приложения
    Windows), служебные (рабочий стол, панель задач) и окна-инструменты (без кнопки на панели задач —
    подсказки, остров, всплывашки) не считаем."""
    own = os.getpid()
    out = []
    cls = ctypes.create_unicode_buffer(64)
    pid = wt.DWORD()
    cloaked = ctypes.c_int()

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hwnd, _):
        if not user32.IsWindowVisible(hwnd) or user32.IsIconic(hwnd):
            return True
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value == own:
            return True
        if user32.GetWindowLongW(hwnd, -20) & 0x80:  # WS_EX_TOOLWINDOW
            return True
        if _dwm.DwmGetWindowAttribute(wt.HWND(hwnd), 14, ctypes.byref(cloaked), ctypes.sizeof(cloaked)) == 0 \
                and cloaked.value:
            return True
        user32.GetClassNameW(hwnd, cls, 64)
        if cls.value in _SKIP_CLASSES:
            return True
        r = cover_rect(hwnd)
        if r and r[2] - r[0] > 4 and r[3] - r[1] > 4:
            out.append(r)
        return True
    user32.EnumWindows(each, 0)
    return out


def overlaps(a, b):
    """Пересекаются ли два прямоугольника (l, t, r, b)."""
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]
