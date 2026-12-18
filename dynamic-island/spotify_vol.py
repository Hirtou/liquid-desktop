"""Громкость внутри Spotify (его собственный ползунок, не микшер Windows) — через UI Automation.

Spotify — это Chromium: дерево доступности он отдаёт, только если запущен с --force-renderer-accessibility
(ensure_flag дописывает флаг в автозапуск и ярлык). Без флага ползунка не видно — read() вернёт None,
и остров покажет громкость Spotify из микшера Windows.

Всё в своём потоке: поиск ползунка ~0.1 с. Свёрнутый Spotify принимает значение со второй записи —
пишем дважды."""

import os
import queue
import threading
import time

import applog

FLAG = "--force-renderer-accessibility"


def make(app):
    """Что двигать для плеера app: (объект, шаг колеса). У Spotify — его ползунок (если виден), у остальных —
    громкость программы в микшере Windows."""
    if (app or "").lower() == "spotify" and not spotify().missing():
        return spotify(), 0.1
    return mixer(), 0.04


_SPOTIFY = _MIXER = None


def spotify():
    global _SPOTIFY
    if _SPOTIFY is None:
        _SPOTIFY = SpotifyVolume()
    return _SPOTIFY


def mixer():
    global _MIXER
    if _MIXER is None:
        _MIXER = AppVolume()
    return _MIXER


class SpotifyVolume:
    def __init__(self):
        self.value = None          # последнее известное значение 0..1 или None (ползунка нет)
        self.wanted = queue.Queue()
        self.asked = 0.0           # когда просили обновить (остров показывает карточку музыки)
        self.read_at = 0.0
        threading.Thread(target=self._run, daemon=True).start()

    def missing(self):
        """Точно нет ползунка (искали и не нашли) — тогда микшер. Пока ищем — считаем, что есть."""
        return self.value is None and getattr(self, "rv", None) is None and getattr(self, "miss_at", 0.0) > 0 \
            and time.monotonic() - self.miss_at < 10

    def read(self):
        """Не блокирует: значение из потока; заодно просит освежить его, если давно."""
        self.asked = time.monotonic()
        return self.value

    def set(self, v):
        v = max(0.0, min(1.0, v))
        self.value = v
        self.wanted.put(v)

    # ---------- поток ----------

    def _run(self):
        try:
            import comtypes
            import comtypes.client as cc
            comtypes.CoInitialize()
            cc.GetModule("UIAutomationCore.dll")
            from comtypes.gen import UIAutomationClient as U
            self.U = U
            self.uia = cc.CreateObject(U.CUIAutomation, interface=U.IUIAutomation)
            self.slider_cond = self.uia.CreatePropertyCondition(U.UIA_ControlTypePropertyId,
                                                                U.UIA_SliderControlTypeId)
        except Exception as _err:
            applog.error("spotify_vol: UI Automation", _err)
            return
        self.rv, self.miss_at = None, 0.0
        while True:
            try:
                v = self.wanted.get(timeout=0.5)
            except queue.Empty:
                v = None
            try:
                if v is not None:
                    while not self.wanted.empty():  # тянут ползунок — нужна только последняя точка
                        v = self.wanted.get_nowait()
                    self._write(v)
                elif time.monotonic() - self.asked < 3 and time.monotonic() - self.read_at > 1.5:
                    self.read_at = time.monotonic()
                    rv = self._slider()
                    self.value = None if rv is None else round(rv.CurrentValue, 3)
            except Exception:
                self.rv = None  # Spotify закрыли или перерисовал интерфейс — найдём заново

    def _write(self, v):
        rv = self._slider()
        if rv is None:
            return
        rv.SetValue(v)
        time.sleep(0.12)
        rv = self._slider(fresh=True) or rv
        rv.SetValue(v)
        self.read_at = time.monotonic() + 2  # Spotify показывает новое не сразу — не перечитывать старое

    def _slider(self, fresh=False):
        """Ползунок громкости Spotify: тот, у которого шкала 0..1 (название переводится — по нему не ищем)."""
        if self.rv is not None and not fresh:
            return self.rv
        if self.rv is None and time.monotonic() - self.miss_at < 10:  # не нашли недавно — не дёргать
            return None
        import psutil
        U = self.U
        pids = {p.pid for p in psutil.process_iter(["name"]) if (p.info["name"] or "").lower() == "spotify.exe"}
        found = None
        if pids:
            wins = self.uia.GetRootElement().FindAll(U.TreeScope_Children, self.uia.CreateTrueCondition())
            for i in range(wins.Length):
                w = wins.GetElement(i)
                if w.CurrentProcessId not in pids or not w.CurrentName:
                    continue
                sliders = w.FindAll(U.TreeScope_Descendants, self.slider_cond)
                for j in range(sliders.Length):
                    rv = sliders.GetElement(j).GetCurrentPattern(U.UIA_RangeValuePatternId) \
                        .QueryInterface(U.IUIAutomationRangeValuePattern)
                    if rv.CurrentMinimum == 0.0 and rv.CurrentMaximum == 1.0:
                        found = rv
                        break
                if found:
                    break
        self.rv = found
        if found is None:
            self.miss_at = time.monotonic()
            self.value = None
        return found


def ensure_flag():
    """Spotify в автозапуске и ярлык в «Пуске» — с флагом доступности, иначе его ползунок не виден."""
    try:
        import winreg
        key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run", 0,
                             winreg.KEY_READ | winreg.KEY_SET_VALUE)
        try:
            cmd, kind = winreg.QueryValueEx(key, "Spotify")
            if FLAG not in cmd:
                winreg.SetValueEx(key, "Spotify", 0, kind, cmd + " " + FLAG)
        except FileNotFoundError:
            pass
        finally:
            winreg.CloseKey(key)
    except Exception as _err:
        applog.error("spotify_vol.ensure_flag: автозапуск", _err)
    lnk = os.path.join(os.environ.get("APPDATA", ""), r"Microsoft\Windows\Start Menu\Programs\Spotify.lnk")
    if os.path.exists(lnk):
        try:
            import comtypes.client as cc
            shell = cc.CreateObject("WScript.Shell", dynamic=True)
            sc = shell.CreateShortcut(lnk)
            if FLAG not in (sc.Arguments or ""):
                sc.Arguments = ((sc.Arguments or "") + " " + FLAG).strip()
                sc.Save()
        except Exception as _err:
            applog.error("spotify_vol.ensure_flag: ярлык", _err)


class AppVolume:
    """Громкость одной программы (как в «Микшере громкости»): у плеера на острове — свой ползунок,
    чтобы не открывать Spotify. Сессии звука ищем по имени процесса, список держим 5 с."""

    def __init__(self):
        self.app, self.found, self.at = None, [], 0.0

    def _sessions(self, app):
        now = time.monotonic()
        if app != self.app or now - self.at > 5:
            self.app, self.at, self.found = app, now, []
            exe = (app or "").lower() + ".exe"
            try:
                from pycaw.pycaw import AudioUtilities
                for s in AudioUtilities.GetAllSessions():
                    if s.Process is not None and s.Process.name().lower() == exe:
                        self.found.append(s.SimpleAudioVolume)
            except Exception as _err:
                applog.error("spotify_vol.AppVolume", _err)
        return self.found

    def read(self, app):
        """Громкость 0..1 или None (у программы сейчас нет звука в системе)."""
        for v in self._sessions(app):
            try:
                return 0.0 if v.GetMute() else round(v.GetMasterVolume(), 3)
            except Exception:
                self.at = 0.0  # сессия умерла — в следующий раз искать заново
        return None

    def set(self, app, level):
        level = max(0.0, min(1.0, level))
        for v in self._sessions(app):
            try:
                v.SetMasterVolume(level, None)
                if level > 0 and v.GetMute():
                    v.SetMute(0, None)
            except Exception:
                self.at = 0.0
