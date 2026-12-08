"""«Сообщить о баге» (кнопка в окне настроек): открывает Telegram-канал проекта. Буфер обмена не трогает.
«Сообщить об ошибке» (меню в трее): архив с журналами на рабочий стол + канал в Telegram (report_zip, внизу).
«Сообщить на GitHub» (меню в трее): открывает в браузере новый issue на GitHub с уже заполненным текстом —
версия, Windows, язык, включённые виджеты и последняя ошибка из журналов виджетов и острова.
Ничего не отправляется само: человек видит текст, дописывает, что случилось, и сам нажимает Submit.
Из журнала перед вставкой убирается личное: имя пользователя и путь к его папке, имя компьютера, почта."""
import json
import os
import re
import sys
import urllib.parse

from PySide6.QtCore import QUrl
from PySide6.QtGui import QDesktopServices

REPO = "Hirtou/liquid-desktop"
TELEGRAM = "https://t.me/Liquid_Desktop"
BOOSTY = "https://boosty.to/liquiddesktop"  # «Поддержать автора»
HERE = os.path.dirname(os.path.abspath(__file__))
PARENT = os.path.dirname(HERE)
MAX_URL = 7500          # длиннее GitHub и браузеры обрезают
STAMP = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d")      # запись журнала начинается со времени
ERR_TAG = re.compile(r"\S+ \S+ (ERR|CRASH|QT)")              # …и это запись об ошибке (applog.py)
_ISLAND = [os.path.join(PARENT, d, "island.log") for d in ("dynamic-island", "остров")]
LOGS = [("widgets", os.path.join(HERE, "widgets.log")),
        ("island", next((p for p in _ISLAND if os.path.exists(p)), _ISLAND[0]))]


def version():
    try:
        with open(os.path.join(PARENT, "version.json"), encoding="utf-8-sig") as f:
            return "build " + str(json.load(f)["build"])
    except (OSError, ValueError, KeyError):
        return "from source"


def windows():
    try:
        v = sys.getwindowsversion()
        return f"Windows {v.major}.{v.minor}.{v.build}"
    except AttributeError:
        return sys.platform


def sanitize(text):
    """Убрать личное: папку пользователя, его имя, имя компьютера, почту."""
    home = os.path.expanduser("~")
    for value, repl in ((home, "~"), (home.replace("\\", "/"), "~")):
        if value and len(value) > 3:
            text = re.sub(re.escape(value), repl, text, flags=re.I)
    for env, repl in (("USERNAME", "<user>"), ("COMPUTERNAME", "<pc>"), ("USERDOMAIN", "<pc>")):
        value = os.environ.get(env, "")
        if len(value) >= 3:
            text = re.sub(r"(?<![A-Za-z0-9])" + re.escape(value) + r"(?![A-Za-z0-9])", repl, text, flags=re.I)
    text = re.sub(r"[\w.+-]+@[\w-]+\.[\w.-]+", "<email>", text)
    return text


def last_error(path, limit):
    """Последняя ошибка из журнала: блок от последнего Traceback / Fatal / Error до конца запуска."""
    try:
        with open(path, "rb") as f:
            f.seek(0, 2)
            f.seek(max(0, f.tell() - 65536))
            text = f.read().decode("utf-8", "replace")
    except OSError:
        return ""
    lines = text.splitlines()
    start = None
    marks = ("[падение]", "[ошибка]", "Traceback", "Fatal Python error", "Windows fatal exception")
    for i in range(len(lines) - 1, -1, -1):
        if any(m in lines[i] for m in marks):
            start = i
            # traceback под заголовком записи — брать с заголовка: там где случилось и что за ошибка
            while start > 0 and "Traceback" in lines[start] and ("[ошибка]" in lines[start - 1]
                                                                  or "[падение]" in lines[start - 1]):
                start -= 1
            break
    if start is None:
        return ""
    block = lines[start:start + 40]
    # дальше нового «=== запуск» и следующей обычной записи журнала не берём
    for j, s in enumerate(block[1:], 1):
        if s.startswith("=== ") or (STAMP.match(s) and not ERR_TAG.match(s)):
            block = block[:j]
            break
    out = sanitize("\n".join(block).strip())
    return out[-limit:]


def visible_widgets():
    try:
        with open(os.path.join(HERE, "config.json"), encoding="utf-8-sig") as f:
            cfg = json.load(f)
        return ", ".join(k for k, v in cfg.items() if isinstance(v, dict) and v.get("visible")) or "none"
    except (OSError, ValueError):
        return "unknown"


def build_url(limit=1800):
    from lang import LANG
    head = (f"**What happened?**\n\n\n**Steps to reproduce**\n1. \n\n---\n"
            f"Liquid Desktop {version()} · {windows()} · language {LANG}\n"
            f"Widgets on screen: {visible_widgets()}\n")
    body = head
    for name, path in LOGS:
        err = last_error(path, limit)
        if err:
            body += (f"\n<details><summary>Last error ({name}.log)</summary>\n\n```\n{err}\n```\n</details>\n")
    query = urllib.parse.urlencode({"title": "Bug: ", "labels": "bug", "body": body})
    url = f"https://github.com/{REPO}/issues/new?{query}"
    if len(url) > MAX_URL and limit > 200:
        return build_url(limit // 2)     # журнал длинный — берём хвост покороче
    return url


def report():
    QDesktopServices.openUrl(QUrl(build_url()))


def chat_text(limit=1200):
    """Отчёт для чата: версия, Windows, язык, виджеты на столе и последняя ошибка (без личного)."""
    from lang import LANG, tr
    text = (tr("Что случилось:") + "\n\n\n---\n"
            f"Liquid Desktop {version()} · {windows()} · {LANG}\n"
            + tr("Виджеты на столе:") + f" {visible_widgets()}\n")
    for name, path in LOGS:
        err = last_error(path, limit)
        if err:
            text += "\n" + tr("Последняя ошибка ({}):").format(name + ".log") + f"\n{err}\n"
    return text


def support():
    """«Поддержать автора»: открыть страницу проекта на Boosty в браузере."""
    QDesktopServices.openUrl(QUrl(BOOSTY))


def report_telegram():
    """Открыть канал в Telegram. В буфер ничего не кладём — у человека там может быть своё."""
    QDesktopServices.openUrl(QUrl(TELEGRAM))


# ---- «Сообщить об ошибке» одним кликом: архив на рабочий стол ----
# Человек из TikTok не заводит аккаунт на GitHub ради issue, а журналы руками не найдёт. Поэтому: архив с журналами
# виджетов и острова, сведениями о компьютере и настройками — на рабочий стол, папка открывается с выделенным файлом,
# открывается Telegram-канал: «отправь файл в комменты». Ничего не отправляется само.
# Личного в архиве нет: журналы — через sanitize(); из настроек — только раздел app, настройки острова и у каждого
# виджета включён ли он, где стоит и какой вид. Текст заметок, дела, город, фото, папки, ключи — не берутся.
SAFE_KEYS = {"visible", "x", "y", "theme", "shape", "scale", "on_top"}
LOG_TAIL = 1024 * 1024  # с конца журнала, не больше мегабайта на файл


def _safe_config(path, whole=False):
    try:
        with open(path, encoding="utf-8-sig") as f:
            cfg = json.load(f)
    except (OSError, ValueError):
        return None
    if whole:  # настройки острова — только флажки и числа
        return {k: v for k, v in cfg.items() if isinstance(v, (bool, int, float)) or k in ("look", "lang", "hotkey")}
    out = {}
    for k, v in cfg.items():
        if not isinstance(v, dict):
            continue
        if k == "app":
            out[k] = v
        else:
            part = {kk: vv for kk, vv in v.items() if kk in SAFE_KEYS}
            if part:
                out[k] = part
    return out


def _system_info():
    lines = [f"Liquid Desktop {version()}", windows(), f"Python {sys.version.split()[0]}"]
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as k:
            lines.append("CPU: " + winreg.QueryValueEx(k, "ProcessorNameString")[0].strip())
    except OSError:
        pass
    lines.append(f"logical CPUs: {os.cpu_count()}")
    try:
        import ctypes
        from ctypes import wintypes

        class DD(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("DeviceName", ctypes.c_wchar * 32),
                        ("DeviceString", ctypes.c_wchar * 128), ("StateFlags", wintypes.DWORD),
                        ("DeviceID", ctypes.c_wchar * 128), ("DeviceKey", ctypes.c_wchar * 128)]
        gpus, i = [], 0
        while True:
            d = DD(); d.cb = ctypes.sizeof(d)
            if not ctypes.windll.user32.EnumDisplayDevicesW(None, i, ctypes.byref(d), 0):
                break
            if d.DeviceString not in gpus:
                gpus.append(d.DeviceString)
            i += 1
        lines.append("GPU: " + "; ".join(gpus))
    except Exception:
        pass
    try:
        import psutil
        lines.append(f"RAM: {psutil.virtual_memory().total / 2**30:.1f} GB")
        names = {p.info["name"].lower() for p in psutil.process_iter(["name"]) if p.info["name"]}
        found = [n for n in ("wallpaper32.exe", "wallpaper64.exe", "lively.exe", "obs64.exe", "rainmeter.exe",
                             "translucenttb.exe", "explorerpatcher.exe", "startallback.exe") if n in names]
        lines.append("also running: " + (", ".join(found) or "none of the known"))
    except Exception:
        pass
    try:
        from PySide6.QtGui import QGuiApplication
        for n, s in enumerate(QGuiApplication.screens()):
            g = s.geometry()
            lines.append(f"screen #{n}: {g.width()}x{g.height()} @{g.x()},{g.y()} "
                         f"scale {s.devicePixelRatio():g} {s.refreshRate():.0f} Hz")
    except Exception:
        pass
    return sanitize("\n".join(lines)) + "\n"


def _log_text(path):
    try:
        with open(path, "rb") as f:
            f.seek(0, 2)
            f.seek(max(0, f.tell() - LOG_TAIL))
            return sanitize(f.read().decode("utf-8", "replace"))
    except OSError:
        return None


def make_zip():
    """Собрать архив отчёта на рабочий стол. Возвращает путь к файлу."""
    import time
    import zipfile
    from PySide6.QtCore import QStandardPaths
    desk = QStandardPaths.writableLocation(QStandardPaths.DesktopLocation) or os.path.expanduser("~")
    path = os.path.join(desk, time.strftime("LiquidDesktop-report-%Y%m%d-%H%M%S.zip"))
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("system.txt", _system_info())
        for name, log in LOGS:
            for suffix, p in (("", log), (".old", log[:-4] + ".old.log")):
                text = _log_text(p)
                if text:
                    z.writestr(f"{name}{suffix}.log", text)
        cfg = _safe_config(os.path.join(HERE, "config.json"))
        if cfg is not None:
            z.writestr("widgets-settings.json", json.dumps(cfg, ensure_ascii=False, indent=1))
        island_cfg = os.path.join(os.path.dirname(LOGS[1][1]), "config.json")
        cfg = _safe_config(island_cfg, whole=True)
        if cfg is not None:
            z.writestr("island-settings.json", json.dumps(cfg, ensure_ascii=False, indent=1))
    return path


def report_zip(tray=None):
    """Пункт «Сообщить об ошибке»: архив на стол, показать его в Проводнике, открыть канал, подсказка в трее."""
    import subprocess
    from lang import tr
    try:
        path = make_zip()
    except Exception as err:
        if tray is not None:
            tray.showMessage(tr("Не удалось собрать отчёт"), str(err))
        report()  # хоть issue на GitHub
        return
    subprocess.Popen(["explorer", "/select,", path])
    report_telegram()
    if tray is not None:
        tray.showMessage(tr("Отчёт об ошибке готов"),
                         tr("Файл {} на рабочем столе. Отправь его в комментарии Telegram-канала "
                            "и напиши, что случилось.").format(os.path.basename(path)))
