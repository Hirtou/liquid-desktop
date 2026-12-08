# Liquid Desktop — © 2026 Hirtou (https://github.com/Hirtou) · MIT License
"""Динамический остров — отдельная программа (как док). Запуск: run.bat или pythonw main.py.

Значок в трее: включить/выключить остров, запуск с Windows, выход. Вторая копия не запускается.
Ошибки — в island.log."""
from lang import tr
import os

for _var in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS"):  # numpy без лишнего пула потоков
    os.environ.setdefault(_var, "1")

# Автозапуск двойной: задача Планировщика (сразу при входе) и запись Run (запасная, Windows запускает её позже).
# Копия из автозапуска, которая видит, что программа уже запущена или ещё запускается, выходит здесь — до
# загрузки Qt и numpy, за доли секунды. Раньше проверка была только через сокет, а его первая копия поднимает
# через несколько секунд загрузки — при старте Windows вторая проскакивала, и работали две копии друг на друге.
import ctypes as _ct  # noqa: E402
import sys as _sys  # noqa: E402
_EARLY = None
if "--cmd" not in _sys.argv and "--restart" not in _sys.argv:
    _k = _ct.WinDLL("kernel32", use_last_error=True)
    _k.CreateMutexW.restype = _ct.c_void_p
    _k.CreateMutexW.argtypes = [_ct.c_void_p, _ct.c_bool, _ct.c_wchar_p]
    _EARLY = _k.CreateMutexW(None, False, r"Local\LiquidDesktop.Island")
    if _ct.get_last_error() == 183:  # ERROR_ALREADY_EXISTS
        _sys.exit(0)

import ctypes  # noqa: E402
import sys  # noqa: E402
import subprocess  # noqa: E402
import time  # noqa: E402
import warnings  # noqa: E402
# pycaw на каждом опросе громкости ругается на устройства без имени (в песочнице, у виртуальных звуковых) —
# это не ошибка, а лог забивало каждые 5 с
warnings.filterwarnings("ignore", message="COMError attempting to get property")
import winreg  # noqa: E402

from PySide6.QtCore import QPointF, QRectF, Qt  # noqa: E402
from PySide6.QtGui import QAction, QColor, QFont, QIcon, QPainter, QPixmap  # noqa: E402
from PySide6.QtNetwork import QLocalServer, QLocalSocket  # noqa: E402
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon  # noqa: E402

ROOT = os.path.dirname(os.path.abspath(__file__))
SERVER = "DynamicIsland-Fluid"
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
RUN_NAME = "DynamicIsland"
STOPPED = os.path.join(ROOT, "stopped")  # остров закрыли через «Выход» — виджеты его не поднимают


def setup_log():
    """Всё, что пошло не так, — в island.log: см. applog.py."""
    import applog
    from lang import LANG
    return applog.setup(os.path.join(ROOT, "island.log"), "Остров", f"язык {LANG}")


def make_icon():
    """Значок: чёрная капсула со светящейся кромкой."""
    pm = QPixmap(64, 64)
    pm.fill(Qt.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.Antialiasing)
    p.setPen(QColor(255, 255, 255, 150))
    p.setBrush(QColor("#0b0b0f"))
    p.drawRoundedRect(QRectF(4, 20, 56, 24), 12, 12)
    p.setPen(Qt.NoPen)
    p.setBrush(QColor("#ff9f0a"))
    p.drawEllipse(QPointF(17, 32), 5, 5)
    p.setBrush(QColor(244, 244, 247))
    p.drawRoundedRect(QRectF(27, 29, 24, 6), 3, 3)
    p.end()
    return QIcon(pm)


def autostart_enabled():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            winreg.QueryValueEx(k, RUN_NAME)
            return True
    except OSError:
        return False


def set_autostart(on):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as k:
        if on:
            pyw = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
            winreg.SetValueEx(k, RUN_NAME, 0, winreg.REG_SZ, f'"{pyw}" "{os.path.join(ROOT, "main.py")}"')
        else:
            try:
                winreg.DeleteValue(k, RUN_NAME)
            except OSError:
                pass
    # подстраховка — задача Планировщика «при входе» (Windows иногда пропускает запись Run): включить/выключить вместе
    try:
        subprocess.run(["schtasks", "/Change", "/TN", RUN_NAME, "/ENABLE" if on else "/DISABLE"],
                       capture_output=True, timeout=10, creationflags=subprocess.CREATE_NO_WINDOW)
    except (OSError, subprocess.SubprocessError):
        pass


_INSTANCE = None
MUTEX = "Local\\LiquidDesktop.Island"


def claim_instance(name):
    """Именованный мьютекс — сразу при старте, до загрузки: сервер-сокет первая копия поднимает только через несколько
    секунд, и при входе в Windows вторая копия (Планировщик + запись Run) успевала проскочить проверку — на столе
    оказывалось по два виджета и острова друг на друге. True — мы первые. Мьютекс живёт, пока жив процесс."""
    global _INSTANCE
    if _EARLY:  # мьютекс уже взят в начале файла (запуск из автозапуска)
        return True
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateMutexW.restype = ctypes.c_void_p
    k.CreateMutexW.argtypes = [ctypes.c_void_p, ctypes.c_bool, ctypes.c_wchar_p]
    _INSTANCE = k.CreateMutexW(None, False, name)
    return ctypes.get_last_error() != 183  # ERROR_ALREADY_EXISTS


def main():
    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(False)
    app.setApplicationDisplayName(tr("Динамический остров"))
    app.setFont(QFont("Segoe UI", 10))
    cmd = sys.argv[sys.argv.index("--cmd") + 1] if "--cmd" in sys.argv else ""
    if "--restart" in sys.argv:  # перезапуск (смена языка): подождать, пока прошлая копия закроется
        for _ in range(50):
            probe = QLocalSocket()
            probe.connectToServer(SERVER)
            if not probe.waitForConnected(100):
                break
            probe.abort()
            time.sleep(0.1)
        for _ in range(50):  # и пока не отпустит мьютекс (процесс ещё завершается)
            if claim_instance(MUTEX):
                break
            ctypes.windll.kernel32.CloseHandle(ctypes.c_void_p(_INSTANCE))
            time.sleep(0.1)
    else:
        first = claim_instance(MUTEX)
        # другая копия ещё загружается — сервер появится позже: команду ждём до 20 с, без команды просто выходим
        for _ in range(1 if first or not cmd else 40):
            sock = QLocalSocket()
            sock.connectToServer(SERVER)
            if sock.waitForConnected(300):  # уже запущен — передать команду и выйти
                if cmd:
                    sock.write(cmd.encode())
                    sock.waitForBytesWritten(300)
                return
            if not first:
                time.sleep(0.2)
        if not first:
            return

    setup_log()  # после проверки: команды вроде --cmd snap — не запуск острова, в лог их не пишем
    import applog
    applog.log_screens(app)
    sys.path.insert(0, ROOT)
    from bridge import settings
    from island import Island
    island = Island()
    # всё, что создано при запуске (Qt, numpy, winrt), сборщик мусора больше не перебирает — его паузы короче,
    # анимация не спотыкается
    import gc
    gc.collect()
    gc.freeze()

    QLocalServer.removeServer(SERVER)
    server = QLocalServer(app)

    def on_command():
        """Читаем по готовности, а не ждём в главном потоке: виджеты раз в 30 с проверяют, жив ли остров,
        и отключаются, ничего не прислав."""
        while server.hasPendingConnections():
            s = server.nextPendingConnection()
            parts = []

            def finish(s=s, parts=parts):
                parts.append(bytes(s.readAll()))
                text = b"".join(parts).decode(errors="ignore").strip()
                if text == "snap":  # показаться снимку экрана на 3 с
                    island.on_screenshot()
                elif text == "quit":  # выключили в настройках виджетов («Динамический остров» — выкл)
                    quit_by_user()
                elif text == "peek weather":  # служебная: раскрыть погоду, как клик по пилюле (проверка анимации)
                    island.open_weather_pill()
                parts.clear()
                s.deleteLater()  # иначе у каждого подключения остаются дескрипторы Windows и память

            s.readyRead.connect(lambda s=s, parts=parts: parts.append(bytes(s.readAll())))
            s.disconnected.connect(finish)
            if s.state() != QLocalSocket.ConnectedState:
                finish()
    def quit_by_user():
        try:  # закрыли сами — виджеты не поднимают остров снова, пока его не запустят вручную
            open(STOPPED, "w").close()
        except OSError:
            pass
        app.quit()

    server.newConnection.connect(on_command)
    server.listen(SERVER)
    try:
        os.remove(STOPPED)
    except OSError:
        pass
    if autostart_enabled():
        set_autostart(True)  # обновить путь, если папку переносили

    tray = QSystemTrayIcon(make_icon(), app)
    tray.setToolTip(tr("Динамический остров"))
    menu = QMenu()
    menu.addAction(tr("Настройки…"), island.open_settings)
    on = QAction(tr("Остров включён"), menu, checkable=True, checked=settings.get("enabled", True))
    on.toggled.connect(island.set_enabled)
    menu.addAction(on)
    keys = island.hotkey.title() if island.hotkey_ok else tr("{} — занята, смени в config.json").format(island.hotkey.title())
    hint = QAction(tr("Спрятать / вернуть: {}").format(keys), menu, enabled=False)
    menu.addAction(hint)
    auto = QAction(tr("Запускать с Windows"), menu, checkable=True, checked=autostart_enabled())
    auto.toggled.connect(set_autostart)
    menu.addAction(auto)
    menu.addSeparator()
    menu.addAction(tr("Выход"), quit_by_user)
    menu.aboutToShow.connect(lambda: on.setChecked(settings.get("enabled", True)))  # могли выключить правым кликом
    tray.setContextMenu(menu)
    tray.show()
    import ctypes
    ctypes.windll.kernel32.GetTickCount64.restype = ctypes.c_ulonglong
    if ctypes.windll.kernel32.GetTickCount64() < 300000:
        # запуск вместе с Windows: панель задач бывает ещё не готова, и значок не появлялся вовсе —
        # поставить его ещё раз, когда вход в систему закончится
        from PySide6.QtCore import QTimer
        for delay in (15000, 60000):
            QTimer.singleShot(delay, lambda: (tray.hide(), tray.show()))
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
