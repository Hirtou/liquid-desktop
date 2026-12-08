"""Сбросить звонок с острова: найти в окне приложения кнопку «Отключиться» и нажать её через
UI Automation (как экранный диктор) — без мыши и без переключения на приложение.

Discord (Electron) отдаёт кнопки только у показанного окна. Если он свёрнут в трей или в панель задач,
окно на миг показывается без фокуса, кнопка нажимается, и окно прячется обратно."""
import applog
import ctypes
import ctypes.wintypes as wt
import threading
import time

import psutil

# точные подписи кнопок (не по началу: у Discord рядом «Откл. звук»)
NAMES = {
    "discord": ("Отключиться", "Disconnect", "Покинуть звонок", "Leave Call", "Завершить звонок", "End Call"),
    "telegram": ("Завершить звонок", "Положить трубку", "End call", "Hang up", "Покинуть", "Leave"),
    "ms-teams": ("Покинуть", "Leave", "Завершить звонок", "Hang up"),
    "skype": ("Завершить звонок", "End call", "Hang up"),
    "whatsapp": ("Завершить звонок", "End call"),
    "viber": ("Завершить звонок", "End call"),
    "zoom": ("Выйти из конференции", "Leave meeting", "End", "Leave"),
}
ALIAS = {"discordptb": "discord", "discordcanary": "discord", "ayugram": "telegram", "teams": "ms-teams"}

u32 = ctypes.windll.user32
SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE = 0, 7, 4
_busy = threading.Lock()


def names_for(exe):
    return NAMES.get(ALIAS.get(exe, exe), ())


def _windows(exe):
    """Главные окна процесса (с заголовком), видимые — первыми."""
    pids = {p.pid for p in psutil.process_iter(["name"])
            if (p.info["name"] or "").lower().removesuffix(".exe") == exe}
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(h, _):
        pid = wt.DWORD()
        u32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value in pids and u32.GetWindowTextLengthW(h) > 0 and not u32.GetWindow(h, 4):  # 4 = GW_OWNER
            found.append(h)
        return True

    u32.EnumWindows(cb, 0)
    found.sort(key=lambda h: not (u32.IsWindowVisible(h) and not u32.IsIconic(h)))
    return found


def _press(exe):
    import comtypes
    import comtypes.client
    comtypes.CoInitialize()
    try:
        comtypes.client.GetModule("UIAutomationCore.dll")
        from comtypes.gen import UIAutomationClient as U
        uia = comtypes.client.CreateObject(U.CUIAutomation, interface=U.IUIAutomation)
        wanted = names_for(exe)
        is_button = uia.CreatePropertyCondition(U.UIA_ControlTypePropertyId, U.UIA_ButtonControlTypeId)
        for h in _windows(exe):
            hidden, iconic = not u32.IsWindowVisible(h), bool(u32.IsIconic(h))
            if hidden or iconic:
                u32.ShowWindow(h, SW_SHOWNOACTIVATE)   # без фокуса: то, что ты делаешь, не перебивается
            try:
                end = time.monotonic() + 3
                while time.monotonic() < end:
                    btns = uia.ElementFromHandle(h).FindAll(U.TreeScope_Descendants, is_button)
                    by_name = {}
                    for i in range(btns.Length):
                        b = btns.GetElement(i)
                        by_name.setdefault(b.CurrentName, b)
                    for name in wanted:
                        b = by_name.get(name)
                        if b is not None:
                            b.GetCurrentPattern(U.UIA_InvokePatternId).QueryInterface(U.IUIAutomationInvokePattern).Invoke()
                            time.sleep(0.3)
                            return name
                    if btns.Length > 5:     # окно уже нарисовано, а кнопки нет — в нём звонка нет
                        break
                    time.sleep(0.25)
            finally:
                if hidden:
                    u32.ShowWindow(h, SW_HIDE)
                elif iconic:
                    u32.ShowWindow(h, SW_SHOWMINNOACTIVE)
        return None
    finally:
        comtypes.CoUninitialize()


def hang_up(exe, done):
    """В фоне; done(имя нажатой кнопки или None) — из того же фонового потока."""
    def run():
        if not _busy.acquire(blocking=False):
            return
        try:
            try:
                result = _press(exe)
            except Exception as e:  # noqa: BLE001 — сбой UI Automation не должен ронять остров
                applog.error("hangup.hang_up.run", e)
                print("сброс звонка не удался:", repr(e), flush=True)
                result = None
            done(result)
        finally:
            _busy.release()
    threading.Thread(target=run, daemon=True).start()
