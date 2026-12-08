"""Что происходит вокруг: кто пишет с микрофона (как точка на айфоне), звонки (Discord, Telegram…),
кто говорит в звонке, раскладка клавиатуры. Всё — из того, что Windows и так знает, без доступа к самим программам."""
import applog
import ctypes
import os
import re
import time
from ctypes import wintypes as wt

from lang import tr

# программы для звонков: exe (без .exe, строчными) -> (название, цвет, ссылка «открыть»)
CALL_APPS = {
    "discord": ("Discord", "#5865F2", "discord://"),
    "discordptb": ("Discord", "#5865F2", "discordptb://"),
    "discordcanary": ("Discord", "#5865F2", "discordcanary://"),
    "telegram": ("Telegram", "#2AABEE", "tg://"),
    "ayugram": ("Telegram", "#2AABEE", "tg://"),
    "zoom": ("Zoom", "#2D8CFF", None),
    "ms-teams": ("Teams", "#6264A7", "msteams:"),
    "teams": ("Teams", "#6264A7", "msteams:"),
    "skype": ("Skype", "#00AFF0", "skype:"),
    "whatsapp": ("WhatsApp", "#25D366", "whatsapp:"),
    "viber": ("Viber", "#7360F2", "viber:"),
}
NICE = {"msedge": "Edge", "chrome": "Chrome", "firefox": "Firefox", "opera": "Opera", "browser": "Яндекс Браузер",
        "obs64": "OBS", "obs32": "OBS", "steamwebhelper": "Steam", "medal": "Medal", "nvidia overlay": "NVIDIA",
        "windowscamera": "Камера", "windowssoundrecorder": "Диктофон", "xboxgamingoverlay": "Xbox Game Bar"}


class Privacy:
    """Кто сейчас пишет звук с микрофона — по сессиям записи звукового движка Windows (так же их видит система).
    Журнал CapabilityAccessManager в реестре с обновления Windows 25H2 (октябрь 2026) больше не ведётся.
    Камеру так не узнать — её список пустой."""

    GRACE = 4.0   # сек: короткие паузы потока (Discord переподключается) — не конец звонка

    def __init__(self):
        self.enum, self.managers, self.devs_at = None, [], 0.0
        self.since = {}      # exe -> (с какого момента пишет, когда видели последний раз)
        self.names = {}      # pid -> имя exe
        # звонок переживает перезапуск острова (смена языка): начало — в файле, если видели меньше минуты назад
        import json, tempfile
        self.saved_path = os.path.join(tempfile.gettempdir(), "island_call.json")
        try:
            with open(self.saved_path, encoding="utf-8") as f:
                self.saved = json.load(f)
        except (OSError, ValueError):
            self.saved = {}
        self.saved_at = 0.0

    def _managers(self):
        """Менеджеры сессий всех активных микрофонов (раз в 10 с — вдруг подключили новый)."""
        now = time.monotonic()
        if self.enum is None or now - self.devs_at > 10:
            import comtypes
            from comtypes import CLSCTX_ALL
            from pycaw.constants import CLSID_MMDeviceEnumerator
            from pycaw.pycaw import IAudioSessionManager2, IMMDeviceEnumerator
            self.devs_at = now
            if self.enum is None:
                self.enum = comtypes.CoCreateInstance(CLSID_MMDeviceEnumerator, IMMDeviceEnumerator,
                                                      comtypes.CLSCTX_INPROC_SERVER)
            coll = self.enum.EnumAudioEndpoints(1, 1)  # eCapture, DEVICE_STATE_ACTIVE
            self.managers = []
            for i in range(coll.GetCount()):
                try:
                    self.managers.append(coll.Item(i).Activate(IAudioSessionManager2._iid_, CLSCTX_ALL, None)
                                         .QueryInterface(IAudioSessionManager2))
                except Exception:
                    continue
        return self.managers

    def _exe(self, pid):
        if pid not in self.names:
            try:
                import psutil
                self.names[pid] = os.path.splitext(psutil.Process(pid).name())[0].lower()
            except Exception:
                self.names[pid] = ""
            if len(self.names) > 500:
                self.names.clear()
        return self.names[pid]

    def recording(self):
        """{exe: True} — кто пишет прямо сейчас (состояние сессии «активна»)."""
        from pycaw.pycaw import IAudioSessionControl2
        out, me = set(), os.getpid()
        for mgr in self._managers():
            try:
                se = mgr.GetSessionEnumerator()
                for j in range(se.GetCount()):
                    ctl = se.GetSession(j)
                    if ctl.GetState() != 1:  # AudioSessionStateActive
                        continue
                    pid = ctl.QueryInterface(IAudioSessionControl2).GetProcessId()
                    if pid and pid != me:
                        exe = self._exe(pid)
                        if exe:
                            out.add(exe)
            except Exception as _err:
                applog.error("sense.Privacy.recording", _err)
                self.devs_at = 0.0  # устройство пропало — пересобрать список
        return out

    def read(self):
        """{"mic": [имена], "cam": [], "call": {app, color, open, since, exe} или None}."""
        now = time.time()
        for exe in self.recording():
            if exe in self.since:
                start = self.since[exe][0]
            else:
                old = self.saved.get(exe)
                start = old[0] if old and now - old[1] < 60 else now
            self.since[exe] = (start, now)
        self.since = {e: v for e, v in self.since.items() if now - v[1] <= self.GRACE}
        call, mic = None, set()
        for exe, (start, _) in sorted(self.since.items(), key=lambda x: x[1][0]):
            mic.add(CALL_APPS[exe][0] if exe in CALL_APPS else tr(NICE[exe]) if exe in NICE else exe.capitalize())
            if exe in CALL_APPS and call is None:
                app, color, link = CALL_APPS[exe]
                call = {"app": app, "color": color, "open": link, "since": start, "exe": exe}
        if call and now - self.saved_at > 10:
            self.saved_at = now
            try:
                import json
                with open(self.saved_path, "w", encoding="utf-8") as f:
                    json.dump({call["exe"]: [call["since"], now]}, f)
            except OSError:
                pass
        return {"mic": sorted(mic), "cam": [], "call": call}


class Voices:
    """Громкость звонка: собеседники (звук программы звонка) и ты (микрофон по умолчанию). 0..1, без записи звука —
    только счётчики пиков Windows."""

    def __init__(self):
        self.meters, self.exe, self.found_at = [], None, 0.0
        self.mic, self.mic_at = None, 0.0

    def _find(self, exe):
        from pycaw.pycaw import AudioUtilities, IAudioMeterInformation
        meters = []
        for s in AudioUtilities.GetAllSessions():
            try:
                if s.Process and os.path.splitext(s.Process.name())[0].lower() == exe:
                    meters.append(s._ctl.QueryInterface(IAudioMeterInformation))
            except Exception:
                continue
        return meters

    def them(self, exe):
        now = time.monotonic()
        if exe != self.exe or now - self.found_at > 4:  # сессии появляются и пропадают — искать заново раз в 4 с
            self.exe, self.found_at = exe, now
            try:
                self.meters = self._find(exe)
            except Exception as _err:
                applog.error("sense.Voices.them", _err)
                self.meters = []
        peak = 0.0
        for m in self.meters:
            try:
                peak = max(peak, m.GetPeakValue())
            except Exception as _err:
                applog.error("sense.Voices.them", _err)
        return peak

    def me(self):
        now = time.monotonic()
        if self.mic is None and now - self.mic_at > 5:
            self.mic_at = now
            try:
                from comtypes import CLSCTX_ALL
                from pycaw.pycaw import AudioUtilities, IAudioMeterInformation
                dev = AudioUtilities.GetMicrophone()
                self.mic = dev.Activate(IAudioMeterInformation._iid_, CLSCTX_ALL, None).QueryInterface(
                    IAudioMeterInformation)
            except Exception as _err:
                applog.error("sense.Voices.me", _err)
                self.mic = None
        try:
            return self.mic.GetPeakValue() if self.mic is not None else 0.0
        except Exception as _err:
            applog.error("sense.Voices.me", _err)
            self.mic = None
            return 0.0

    def drop(self):
        self.meters, self.exe, self.mic = [], None, None


# ---------- раскладка ----------
_user32 = ctypes.WinDLL("user32", use_last_error=True)
_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_user32.GetForegroundWindow.restype = wt.HWND
_user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
_user32.GetWindowThreadProcessId.restype = wt.DWORD
_user32.GetKeyboardLayout.argtypes = [wt.DWORD]
_user32.GetKeyboardLayout.restype = ctypes.c_void_p
_kernel32.GetLocaleInfoW.argtypes = [wt.DWORD, wt.DWORD, wt.LPWSTR, ctypes.c_int]


def _locale(lcid, what):
    buf = ctypes.create_unicode_buffer(85)
    return buf.value if _kernel32.GetLocaleInfoW(lcid, what, buf, 85) else ""


def layout():
    """(окно, код языка раскладки) — у окна впереди; (None, 0), если не узнать."""
    hwnd = _user32.GetForegroundWindow()
    if not hwnd:
        return None, 0
    tid = _user32.GetWindowThreadProcessId(hwnd, None)
    hkl = _user32.GetKeyboardLayout(tid) or 0
    return hwnd, hkl & 0xFFFF


def layout_names(lcid):
    """0x419 -> ("RU", "Русский")."""
    code = _locale(lcid, 0x59).upper() or "?"           # LOCALE_SISO639LANGNAME
    native = _locale(lcid, 0x04)                        # LOCALE_SNATIVELANGUAGENAME
    return code[:3], native[:1].upper() + native[1:]


class Watcher:
    """Фоновый поток: раз в секунду — кто держит микрофон/камеру, во время звонка 10 раз в секунду — кто говорит.
    Главный поток (анимация острова) только читает готовое: .state, .them, .me."""

    def __init__(self):
        import threading
        self.state = {"mic": [], "cam": [], "call": None}
        self.them = self.me = 0.0
        self.notes = []   # новые уведомления — остров забирает по одному
        self.alive = True
        threading.Thread(target=self._run, daemon=True, name="sense").start()

    def _run(self):
        try:
            import comtypes
            comtypes.CoInitialize()  # pycaw из своего потока
        except Exception as _err:
            applog.error("sense.Watcher._run", _err)
        priv, voices, notes, last, last_n = Privacy(), Voices(), Notifications(), 0.0, 0.0
        while self.alive:
            now = time.monotonic()
            if now - last >= 1.0:
                last = now
                try:
                    self.state = priv.read()
                except Exception as _err:
                    applog.error("sense.Watcher._run", _err)
            if now - last_n >= 1.5:
                last_n = now
                try:
                    self.notes.extend(notes.read())
                except Exception as _err:
                    applog.error("sense.Watcher._run", _err)
            call = self.state.get("call")
            if call:
                self.them = voices.them(call["exe"])
                self.me = voices.me()
                time.sleep(0.1)
            else:
                if self.them or self.me:
                    voices.drop()
                    self.them = self.me = 0.0
                time.sleep(0.5)


# ---------- уведомления ----------
# у программ без «пакета» Windows не даёт подписаться на уведомления (UserNotificationListener),
# но свою базу уведомлений хранит в профиле пользователя — её и читаем (только чтение, ничего не меняем)
NOTIF_DB = os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db")
NOTIF_APPS = [  # кусок id программы (строчными) -> (название, цвет, ссылка «открыть»)
    ("discord", ("Discord", "#5865F2", "discord://")),
    ("telegram", ("Telegram", "#2AABEE", "tg://")),
    ("whatsapp", ("WhatsApp", "#25D366", "whatsapp:")),
    ("viber", ("Viber", "#7360F2", "viber:")),
    ("teams", ("Teams", "#6264A7", "msteams:")),
    ("outlook", ("Outlook", "#0F6CBD", "outlookmail:")),
    ("steam", ("Steam", "#66C0F4", "steam://open/main")),
    ("chrome", ("Chrome", "#4285F4", None)),
    ("msedge", ("Edge", "#0C59A4", None)),
    ("spotify", ("Spotify", "#1DB954", "spotify:")),
]
NOTIF_SKIP = ("immersivecontrolpanel", "windows.systemtoast", "securityandmaintenance", "kaspersky", "claude")


def notif_app(primary):
    low = primary.lower()
    for part, info in NOTIF_APPS:
        if part in low:
            return info
    base = re.split(r"[!._]", primary)
    name = next((b for b in reversed(base) if b and not b.isdigit() and len(b) > 2), primary)
    return name[:1].upper() + name[1:], "#8e8e93", None


class Notifications:
    """Новые уведомления Windows: [{app, color, open, title, text, image}] с прошлого раза."""

    def __init__(self):
        self.last = None   # номер последнего виденного (при запуске старые не показываем)

    def read(self):
        import sqlite3
        if not os.path.exists(NOTIF_DB):
            return []
        try:
            con = sqlite3.connect(f"file:{NOTIF_DB}?mode=ro", uri=True, timeout=0.5)
        except sqlite3.Error:
            return []
        try:
            if self.last is None:
                self.last = con.execute("select max([Order]) from Notification").fetchone()[0] or 0
                return []
            rows = con.execute("""select n.[Order], h.PrimaryId, n.Payload from Notification n
                                  join NotificationHandler h on h.RecordId = n.HandlerId
                                  where n.[Order] > ? and n.Type = 'toast' order by n.[Order]""", (self.last,)).fetchall()
        except sqlite3.Error:
            return []
        finally:
            con.close()
        out = []
        for order, primary, payload in rows:
            self.last = max(self.last, order)
            if any(s in primary.lower() for s in NOTIF_SKIP):
                continue
            item = parse_toast(payload)
            if item and (item["title"] or item["text"]):
                app, color, link = notif_app(primary)
                out.append({**item, "app": app, "color": color, "open": link})
        return out[-3:]  # пачкой пришло много — хватит последних


def parse_toast(payload):
    import xml.etree.ElementTree as ET
    try:
        xml = payload.decode("utf-8", "replace") if isinstance(payload, bytes) else payload
        root = ET.fromstring(xml)
    except (ET.ParseError, AttributeError):
        return None
    texts = [" ".join((t.text or "").split()) for t in root.iter("text")]
    texts = [t for t in texts if t]
    image = None
    for img in root.iter("image"):
        src = img.get("src") or ""
        if src.startswith("file:///"):
            src = src[8:]
        if src and os.path.exists(src):
            image = src
            break
    return {"title": texts[0] if texts else "", "text": " ".join(texts[1:3]), "image": image}
