"""Разделы общего окна (каталог виджетов): «Остров», «Погода» и «Темы». Раздел «Виджеты» — сам каталог в main.py.

Остров — отдельная программа со своим config.json (папка «остров» или «dynamic-island» рядом с виджетами).
Раздел «Остров» правит этот файл, остров замечает изменение сам (следит за файлом) и сразу применяет.
Раздел «Погода» — место и сайт погоды для виджетов «Погода», «Метеочасы», «Солнце» и пилюли острова.
Переключатели и сегменты — те же классы, что в каталоге (их передаёт main.py: тут их импортировать нельзя)."""
import applog
import json
import os
import threading
import time

from PySide6.QtCore import QPointF, QRectF, Qt, QTimer, Signal
from PySide6.QtGui import (QColor, QConicalGradient, QFont, QKeySequence, QLinearGradient, QPainter, QPainterPath,
                           QPen, QPixmap)
from PySide6.QtWidgets import (QAbstractButton, QFrame, QGraphicsOpacityEffect, QGridLayout, QHBoxLayout, QLabel,
                               QKeySequenceEdit, QLineEdit, QSizePolicy, QSlider, QVBoxLayout, QWidget)

import skins
import theme_editor
from core import ROOT, GlassFrame, activity, config, set_custom, set_glow_size, set_skin
from lang import LANGS, tr



def replace_retry(tmp, path):
    """os.replace, но файл в этот миг может читать другая программа (виджеты ↔ остров) — Windows не даёт
    его заменить, и раньше это роняло программу. Ждём и пробуем ещё; не вышло — правка не сохранится, но и не упадём."""
    import time as _t
    for attempt in range(8):
        try:
            os.replace(tmp, path)
            return True
        except PermissionError:
            _t.sleep(0.03 * (attempt + 1))
    return False

def island_dir():
    """Папка острова рядом с виджетами (у себя — «остров», в публичной версии — «dynamic-island»)."""
    parent = os.path.dirname(ROOT)
    for name in ("остров", "dynamic-island"):
        path = os.path.join(parent, name)
        if os.path.isfile(os.path.join(path, "island.py")):
            return path
    return None


ISLAND_SERVER = "DynamicIsland-Fluid"  # окно-сервер острова (его main.py)
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
RUN_NAME = "DynamicIsland"


def island_running():
    import ipc
    return ipc.alive(ISLAND_SERVER)  # без ожидания в главном потоке (см. ipc.py)


def island_autostart(folder):
    """Остров запускается с Windows (запись Run ведёт в эту папку острова)."""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            cmd = winreg.QueryValueEx(k, RUN_NAME)[0]
    except OSError:
        return False
    return os.path.normcase(os.path.join(folder, "main.py")) in os.path.normcase(cmd)


def set_island_program(folder, on):
    """«Динамический остров» вкл/выкл целиком. Выкл — закрыть, снять автозапуск, сторож виджетов его не поднимает
    (файл stopped). Вкл — автозапуск обратно и запустить. Остаются только виджеты — или всё вместе."""
    import subprocess
    import sys
    import winreg
    from PySide6.QtCore import QProcess
    from PySide6.QtNetwork import QLocalSocket
    stopped = os.path.join(folder, "stopped")
    main_py = os.path.join(folder, "main.py")
    pyw = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
    if not os.path.isfile(pyw):
        pyw = sys.executable
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as k:
        if on:
            winreg.SetValueEx(k, RUN_NAME, 0, winreg.REG_SZ, f'"{pyw}" "{main_py}"')
        elif island_autostart(folder):  # чужую запись (другая копия острова) не трогаем
            winreg.DeleteValue(k, RUN_NAME)
    try:  # подстраховка автозапуска — задача Планировщика (есть не у всех): включить/выключить вместе
        subprocess.run(["schtasks", "/Change", "/TN", RUN_NAME, "/ENABLE" if on else "/DISABLE"],
                       capture_output=True, timeout=10, creationflags=subprocess.CREATE_NO_WINDOW)
    except (OSError, subprocess.SubprocessError):
        pass
    if on:
        try:
            os.remove(stopped)
        except OSError:
            pass
        if not island_running():
            QProcess.startDetached(pyw, [main_py], folder)
        return
    open(stopped, "w").close()  # сторож виджетов не поднимет остров снова
    import ipc
    ipc.send(ISLAND_SERVER, b"quit")


class IslandConfig:
    """config.json острова: читаем каждый раз заново (остров тоже пишет в него), пишем целиком и атомарно."""

    def __init__(self, folder):
        self.path = os.path.join(folder, "config.json") if folder else None

    def read(self):
        try:
            with open(self.path, encoding="utf-8-sig") as f:
                data = json.load(f)
            return data if isinstance(data, dict) else {}
        except (OSError, ValueError, TypeError):
            return {}

    def get(self, key, default=None):
        return self.read().get(key, default)

    def set(self, key, value):
        if not self.path:
            return
        data = self.read()
        if value is None:
            data.pop(key, None)
        else:
            data[key] = value
        tmp = self.path + ".widgets.tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False, indent=1)
        replace_retry(tmp, self.path)


def set_active(w, on):
    """Сейчас не поменять — бледно. Без QGraphicsOpacityEffect: страница въезжает с таким же эффектом,
    а эффект внутри эффекта Qt не рисует — отключённые переключатели пропадали на время перелистывания.
    Свои переключатели (Switch, Segmented) бледнеют сами, ползунок — стилем «disabled»."""
    w.setEnabled(on)
    if isinstance(w.graphicsEffect(), QGraphicsOpacityEffect):
        w.setGraphicsEffect(None)


LOOK_DEFAULT = {"acrylic": True, "blur": 6, "haze": 50, "fill": 62, "theme": "dark"}


def section_card(title, sub=None):
    """Карточка раздела: заголовок, подпись и сетка «название — переключатель»."""
    card = GlassFrame(objectName="card")
    lay = QVBoxLayout(card)
    lay.setContentsMargins(20, 16, 20, 18)
    lay.setSpacing(10)
    head = QLabel(title)
    head.setStyleSheet("font-size: 16px; font-weight: 600;")
    lay.addWidget(head)
    if sub:
        s = QLabel(sub, objectName="dim", wordWrap=True)
        s.setStyleSheet("font-size: 12px;")
        lay.addWidget(s)
    grid = QGridLayout()
    grid.setHorizontalSpacing(16)
    grid.setVerticalSpacing(12)
    grid.setColumnStretch(3, 1)
    lay.addLayout(grid)
    return card, grid


class IslandPage(QWidget):
    """Всё, что было в окне настроек острова: вид, стекло, что показывать."""

    def __init__(self, Switch, Segmented):
        super().__init__()
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.folder = island_dir()
        self.cfg = IslandConfig(self.folder)
        self.quiet = False
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)
        if not self.folder:
            lay.addWidget(QLabel(tr("Динамический остров не найден рядом с виджетами."), objectName="dim"))
            lay.addStretch()
            return

        # ---- вид
        card, grid = section_card(tr("Вид"), tr("Всё применяется сразу — остров подхватывает изменения сам."))
        row = 0
        self.program = Switch()
        self.program.toggled.connect(self.set_program)
        self.program_note = QLabel("", objectName="dim")
        self.program_note.setStyleSheet("font-size: 12px;")
        self.program_until = 0.0  # пока остров запускается/закрывается — переключатель не дёргаем по опросу
        row = self.add_row(grid, row, tr("Динамический остров"), self.program,
                           tr("Выкл — остров закрывается и больше не запускается с Windows: остаются только виджеты.\n"
                              "Вкл — запускается сейчас и снова с Windows."), self.program_note)
        self.enabled = Switch()
        self.enabled.toggled.connect(lambda on: self.put("enabled", bool(on)))
        row = self.add_row(grid, row, tr("Показывать остров"), self.enabled,
                           tr("Выкл — остров спрятан, программа работает (вернуть — тут, в трее острова или "
                              "горячей клавишей)."))
        self.font = QSlider(Qt.Horizontal, minimum=80, maximum=140, singleStep=5, pageStep=10)
        self.font.setFixedWidth(220)
        self.font_value = QLabel("", objectName="dim")
        self.font_value.setFixedWidth(46)
        self.font.valueChanged.connect(self.set_font)
        row = self.add_row(grid, row, tr("Размер текста"), self.font,
                           tr("Крупнее текст — капсула чуть шире, чтобы всё влезало."), self.font_value)
        self.lang = Segmented([("auto", tr("Авто"))] + list(LANGS), "auto")
        self.lang.changed.connect(lambda name: self.put("lang", None if name == "auto" else name))
        row = self.add_row(grid, row, tr("Язык"), self.lang,
                           tr("Авто — как у виджетов. Остров меняет язык перезапуском (пара секунд)."))
        self.streams = Switch()
        self.streams.toggled.connect(lambda on: self.put("on_streams", bool(on)))
        row = self.add_row(grid, row, tr("Видно в стримах"), self.streams,
                           tr("Обычно остров прячется от снимков экрана — так живой акрил видит, что под ним;\n"
                              "при PrtSc и Win+Shift+S он показывается сам.\n"
                              "Включи, чтобы остров было видно в демонстрации экрана Discord, OBS и записи экрана.\n"
                              "Тогда стекло берётся из окна под островом (обновляется чуть реже)."))
        lay.addWidget(card)

        # ---- стекло
        card, grid = section_card(tr("Стекло"))
        row = 0
        self.follow = Switch()
        self.follow.toggled.connect(self.set_follow)
        row = self.add_row(grid, row, tr("Как у виджетов"), self.follow,
                           tr("Брать акрил, размытие, замутнение и тему из раздела «Виджеты».\n"
                              "Выключи — и настраивай остров отдельно."))
        self.acrylic = Switch()
        self.acrylic.toggled.connect(lambda on: self.put_look("acrylic", bool(on)))
        row = self.add_row(grid, row, tr("Акрил"), self.acrylic,
                           tr("Вкл — под островом размыто то, что за ним. Выкл — простая капсула («Заливка»)."))
        self.sliders = {}
        for key, text, lo, hi, unit, tip in (
                ("blur", tr("Размытие"), 0, 10, "", tr("0 — почти чётко, 10 — сплошные мягкие пятна.")),
                ("haze", tr("Замутнение"), -50, 100, "%", tr("0 — прозрачнее, 100 — почти сплошное стекло.\n"
                                                             "В минусе — сочные, яркие цвета под стеклом.")),
                ("fill", tr("Заливка"), 20, 100, "%", tr("Плотность капсулы без акрила. 100% — сплошная."))):
            slider = QSlider(Qt.Horizontal, minimum=lo, maximum=hi)
            slider.setFixedWidth(220)
            value = QLabel("", objectName="dim")
            value.setFixedWidth(46)
            slider.valueChanged.connect(lambda v, k=key: self.put_look(k, v))
            row = self.add_row(grid, row, text, slider, tip, value)
            self.sliders[key] = (slider, value, unit)
        self.theme = Segmented([("auto", tr("Авто")), ("dark", tr("Тёмная")), ("light", tr("Светлая"))], "dark")
        self.theme.changed.connect(lambda name: self.put_look("theme", name))
        row = self.add_row(grid, row, tr("Тема"), self.theme,
                           tr("Авто — по тому, что под островом: над светлым — светлое стекло."))
        self.glass_rows = [self.acrylic, self.theme] + [s for s, _, _ in self.sliders.values()]
        lay.addWidget(card)

        # ---- что показывать
        card, grid = section_card(tr("Что показывать"))
        row = 0
        self.shows = {}
        for key, text, tip in (
                ("always", tr("Всегда показывать"), tr("Время всегда в центре острова, наведёшь — и дата; музыка и другие дела — каплями справа, "
                                                       "клик по капле — в центр. Выкл — остров прячется, пока нечего показать.")),
                ("weather_idle", tr("Погода"), tr("Маленькая пилюля с погодой слева от острова; клик — по часам.")),
                ("calls", tr("Звонки"), tr("Discord, Telegram, Zoom…: время звонка, кто говорит, кнопка «сбросить».")),
                ("notifications", tr("Уведомления"), tr("Telegram, Discord и другие: от кого и первая строка.")),
                ("privacy", tr("Микрофон"), tr("Оранжевая точка, пока какая-то программа пишет с микрофона.")),
                ("layout_toast", tr("Раскладка"), tr("Короткое «RU · Русский», когда меняешь язык ввода."))):
            sw = Switch()
            sw.toggled.connect(lambda on, k=key: self.put(k, bool(on)))
            row = self.add_row(grid, row, text, sw, tip)
            self.shows[key] = sw
        self.line = Switch()
        self.line.toggled.connect(lambda on: self.put("line", bool(on)))
        row = self.add_row(grid, row, tr("Линия"), self.line, tr("Свёрнутый остров — тонкая полоска вверху экрана. Смахни остров вверх — свернётся в линию, нажми на линию — раскроется. Звонки, уведомления и вопросы помощника всё равно показываются целиком."))
        self.hotkey = QKeySequenceEdit()
        self.hotkey.setMaximumSequenceLength(1)
        self.hotkey.setFixedWidth(180)
        self.hotkey.editingFinished.connect(self.put_hotkey)
        row = self.add_row(grid, row, tr("Горячая клавиша"), self.hotkey,
                           tr("Спрятать / вернуть остров. Щёлкни по полю и нажми новое сочетание: Ctrl, Alt, Shift или Win и латинская буква, цифра или F1–F24."))
        hint = QLabel(tr("Сочетание не срабатывает — значит, оно занято другой программой: выбери другое."), objectName="dim", wordWrap=True)
        hint.setStyleSheet("font-size: 12px;")
        grid.addWidget(hint, row, 0, 1, 4)
        lay.addWidget(card)
        self.agents_card(lay, Switch)
        lay.addStretch()
        # остров сам тоже пишет в файл (вкл/выкл из трея) — пока раздел открыт, показываем свежее
        self.watch = QTimer(self, interval=1000, timeout=self.load)

    @staticmethod
    def add_row(grid, row, text, control, tip, extra=None):
        label = QLabel(text)
        label.setToolTip(tip)
        control.setToolTip(tip)
        grid.addWidget(label, row, 0)
        grid.addWidget(control, row, 1, Qt.AlignLeft)
        if extra is not None:
            grid.addWidget(extra, row, 2)
        return row + 1

    def agents_card(self, lay, Switch):
        """AI-помощники на острове: показывать ли и к кому подключиться (хуки в настройках каждого помощника)."""
        import agent_connect
        self.ac = agent_connect
        self.agent_rows, self.agent_err = {}, {}
        card, grid = section_card(tr("AI-помощники"), tr("Остров показывает, чем занят помощник: думает, правит файл, "
                                                          "ждёт твоего ответа. Хук передаёт только это — без текста "
                                                          "разговора и содержимого файлов."))
        row = 0
        sw = Switch()
        sw.toggled.connect(lambda on: self.put("agents", bool(on)))
        row = self.add_row(grid, row, tr("Показывать на острове"), sw,
                           tr("Выкл — помощники на острове не появляются (подключение остаётся)."))
        self.shows["agents"] = sw
        for agent in agent_connect.ORDER:
            s = Switch()
            note = QLabel("", objectName="dim")
            note.setStyleSheet("font-size: 12px;")
            s.toggled.connect(lambda on, a=agent: self.set_agent(a, on))
            row = self.add_row(grid, row, agent_connect.AGENTS[agent]["title"], s,
                               tr("Вкл — в настройки помощника добавятся хуки (прежний файл сохранится копией рядом).\n"
                                  "Выкл — наши хуки убираются, чужие остаются."), note)
            self.agent_rows[agent] = (s, note)
        lay.addWidget(card)

    def load_agents(self):
        for agent, (s, note) in self.agent_rows.items():
            have = self.ac.installed(agent)
            on = self.ac.connected(agent)
            s.set_quiet(on)
            set_active(s, have or on)
            if agent in self.agent_err:
                text = self.agent_err[agent]
            elif not have:
                text = tr("не установлен")
            elif not on:
                text = ""
            elif agent == "codex":
                text = tr("подключён — в Codex один раз подтверди хук командой /hooks")
            elif agent == "antigravity":
                text = tr("подключён — с новой задачи (не видно — перезапусти Antigravity)")
            else:
                text = tr("подключён")
            note.setText(text)

    def set_agent(self, agent, on):
        if self.quiet:
            return
        try:
            if on:
                self.ac.connect(agent)
            else:
                self.ac.disconnect(agent)
            self.agent_err.pop(agent, None)
        except (OSError, ValueError):
            self.agent_err[agent] = tr("не вышло: файл настроек помощника не читается")
        self.load_agents()

    # ---------- данные ----------

    def look(self, data):
        if data.get("follow_widgets", True):
            app = config.section("app")
            return {k: app.get(k, v) for k, v in LOOK_DEFAULT.items()}
        own = data.get("look") or {}
        return {k: own.get(k, v) for k, v in LOOK_DEFAULT.items()}

    def load(self):
        if not self.folder:
            return
        data = self.cfg.read()
        look = self.look(data)
        follow = data.get("follow_widgets", True)
        self.quiet = True
        try:
            self.enabled.set_quiet(data.get("enabled", True))
            fs = int(data.get("font_scale", 100))
            if self.font.value() != fs:
                self.font.setValue(fs)
            self.font_value.setText(f"{fs}%")
            self.lang.set_quiet(data.get("lang") or "auto")
            self.streams.set_quiet(bool(data.get("on_streams", False)))
            self.follow.set_quiet(follow)
            self.acrylic.set_quiet(bool(look["acrylic"]))
            for key, (slider, value, unit) in self.sliders.items():
                if slider.value() != int(look[key]):
                    slider.setValue(int(look[key]))
                value.setText(f"{int(look[key])}{unit}")
            self.theme.set_quiet(look["theme"])
            for key, sw in self.shows.items():
                sw.set_quiet(data.get(key, True))
            self.line.set_quiet(bool(data.get("line", False)))
        finally:
            self.quiet = False
        for w in self.glass_rows:  # «как у виджетов» — своё стекло не поменять
            set_active(w, not follow)
        set_active(self.sliders["fill"][0], not follow and not look["acrylic"])
        self.load_agents()
        self.load_program()
        if not self.hotkey.hasFocus():  # пока набирают новое сочетание — не затирать
            keys = (data.get("hotkey") or "ctrl+alt+i").lower().replace("win", "meta")
            self.hotkey.setKeySequence(QKeySequence(keys))

    def put_hotkey(self):
        """Новое сочетание -> «ctrl+alt+i» в настройки острова (он подхватит сам). Не подошло — вернуть прежнее."""
        if self.quiet:
            return
        text = self.hotkey.keySequence().toString(QKeySequence.PortableText).lower().replace("meta", "win")
        *mods, key = text.split("+") if text else [""]
        ok = bool(mods) and all(m in ("ctrl", "alt", "shift", "win") for m in mods) and key.isascii() and (
            len(key) == 1 and key.isalnum() or key[:1] == "f" and key[1:].isdigit() and 1 <= int(key[1:]) <= 24)
        if ok:
            self.cfg.set("hotkey", text)
        self.hotkey.clearFocus()
        self.load()

    def put(self, key, value):
        if self.quiet:
            return
        self.cfg.set(key, value)

    def load_program(self):
        """Остров работает или запустится с Windows — переключатель «Динамический остров» включён."""
        if time.monotonic() < self.program_until:
            return
        running = island_running()
        on = running or (island_autostart(self.folder) and not os.path.exists(os.path.join(self.folder, "stopped")))
        self.program.set_quiet(on)
        self.program_note.setText("" if on == running else tr("запустится с Windows") if on else "")
        set_active(self.enabled, on)

    def set_program(self, on):
        if self.quiet:
            return
        try:
            set_island_program(self.folder, bool(on))
            self.program_note.setText(tr("запускается…") if on else tr("выключен — остались только виджеты"))
        except OSError:
            self.program_note.setText(tr("не вышло: нет доступа к автозапуску"))
        self.program_until = time.monotonic() + 6  # дать острову запуститься / закрыться
        set_active(self.enabled, bool(on))

    def set_font(self, value):
        value = round(value / 5) * 5
        self.font_value.setText(f"{value}%")
        if not self.quiet and value != int(self.cfg.get("font_scale", 100)):
            self.cfg.set("font_scale", value)

    def set_follow(self, on):
        if self.quiet:
            return
        data = self.cfg.read()
        if not on and not data.get("look"):  # свои начинаются с тех, что у виджетов
            self.cfg.set("look", self.look(data))
        self.cfg.set("follow_widgets", bool(on))
        self.load()

    def put_look(self, key, value):
        if self.quiet:
            return
        data = self.cfg.read()
        if data.get("follow_widgets", True):
            return
        look = dict(data.get("look") or self.look(data))
        look[key] = value
        self.cfg.set("look", look)
        self.load()

    def showEvent(self, event):
        super().showEvent(event)
        if self.folder:
            self.load()
            self.watch.start()

    def hideEvent(self, event):
        if self.folder:
            self.watch.stop()


class PlaceButton(QAbstractButton):
    """Строка найденного места: название крупно, область и страна мелко."""

    def __init__(self, place):
        super().__init__()
        self.place = place
        self.setCursor(Qt.PointingHandCursor)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(12, 6, 12, 6)
        name = QLabel(place["city"])
        name.setStyleSheet("font-size: 14px; font-weight: 600;")
        region = QLabel(place.get("region", ""), objectName="dim")
        region.setStyleSheet("font-size: 12px;")
        lay.addWidget(name)
        lay.addWidget(region, 1)
        self.setMinimumHeight(36)

    def paintEvent(self, event):
        if self.underMouse():
            from PySide6.QtGui import QColor, QPainter
            p = QPainter(self)
            p.setRenderHint(QPainter.Antialiasing)
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(128, 128, 140, 50))
            p.drawRoundedRect(self.rect(), 12, 12)

    def enterEvent(self, event):
        self.update()

    def leaveEvent(self, event):
        self.update()


class WeatherPage(QWidget):
    """Место и сайт погоды — общие для виджетов погоды и пилюли острова."""
    found = Signal(object)
    fetched = Signal(object)

    def __init__(self, Switch, Segmented, PillButton):
        super().__init__()
        self.setAttribute(Qt.WA_TranslucentBackground)
        from widgets import weather as W
        self.W = W
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)

        card, grid = section_card(tr("Место"), tr("Для виджетов «Погода», «Метеочасы», «Солнце» и пилюли погоды "
                                                  "в острове."))
        self.now = QLabel("")
        self.now.setStyleSheet("font-size: 14px;")
        grid.addWidget(QLabel(tr("Сейчас")), 0, 0)
        grid.addWidget(self.now, 0, 1, 1, 3)
        self.query = QLineEdit(placeholderText=tr("Город или село"))
        self.query.setFixedWidth(280)
        self.query.setToolTip(tr("Напиши название города или села и нажми Enter"))
        self.query.returnPressed.connect(self.search)
        find = PillButton(tr("Найти"))
        find.setToolTip(tr("Искать место по названию"))
        find.clicked.connect(self.search)
        grid.addWidget(QLabel(tr("Сменить")), 1, 0)
        grid.addWidget(self.query, 1, 1)
        grid.addWidget(find, 1, 2, Qt.AlignLeft)
        self.status = QLabel("", objectName="dim")
        self.status.setStyleSheet("font-size: 12px;")
        grid.addWidget(self.status, 2, 1, 1, 3)
        self.results = QVBoxLayout()
        self.results.setSpacing(2)
        grid.addLayout(self.results, 3, 0, 1, 4)
        lay.addWidget(card)

        card, grid = section_card(tr("Откуда погода"), tr("Сайты с ключом (Яндекс, OpenWeatherMap) — ключ "
                                                          "вписывается в меню виджета «Погода» (правый клик)."))
        self.sources = {}
        row = 0
        for name, label in W.SOURCES.items():
            sw = Switch()
            # как переключатель «один из»: выключить выбранный нельзя — выбирают другой
            sw.toggled.connect(lambda on, n=name: self.set_source(n) if on else QTimer.singleShot(0, self.load))
            sw.setToolTip(tr("Брать погоду из этого источника"))
            text = label + (tr(" (свой ключ)") if name in W.KEYS else "")
            grid.addWidget(QLabel(text), row, 0)
            grid.addWidget(sw, row, 1, Qt.AlignLeft)
            self.sources[name] = sw
            row += 1
        lay.addWidget(card)
        lay.addStretch()
        self.found.connect(self.show_found)
        self.fetched.connect(lambda _: self.load())

    def load(self):
        cfg = config.section("weather")
        city = cfg.get("city") or tr("не выбрано")
        try:
            with open(self.W.NOW_FILE, encoding="utf-8") as f:
                snap = json.load(f)
            if time.time() - snap.get("updated", 0) < 2 * 3600 and snap.get("city") == cfg.get("city"):
                city += f"  ·  {snap['temp']:+d}°, {snap.get('text', '')}"
        except (OSError, ValueError, KeyError, TypeError):
            pass
        self.now.setText(city)
        now = self.W.current_source(cfg)
        for name, sw in self.sources.items():
            sw.set_quiet(name == now)
            set_active(sw, name not in self.W.KEYS or self.W.valid_key(cfg.get(self.W.KEYS[name])))

    def showEvent(self, event):
        super().showEvent(event)
        self.load()

    def search(self):
        text = self.query.text().strip()
        if not text:
            return
        self.status.setText(tr("ищу…"))

        def work():
            try:
                places = self.W.find_places(text)
            except Exception as ex:  # нет сети
                applog.error("sections.search.work", ex)
                places = tr("нет связи ({})").format(type(ex).__name__)
            try:
                self.found.emit(places)
            except RuntimeError:
                pass
        threading.Thread(target=work, daemon=True).start()

    def clear_results(self):
        while self.results.count():
            w = self.results.takeAt(0).widget()
            if w:
                w.hide()  # сразу, а не на следующем витке: старые результаты не мигают под новыми
                w.setParent(None)
                w.deleteLater()

    def show_found(self, places):
        self.clear_results()
        if isinstance(places, str):
            self.status.setText(places)
            return
        if not places:
            self.status.setText(tr("город не найден"))
            return
        self.status.setText(tr("Выбери своё:"))
        for p in places[:6]:
            b = PlaceButton(p)
            b.clicked.connect(lambda _=False, p=p: self.choose(p))
            self.results.addWidget(b)

    def choose(self, place):
        self.W.set_place(place)
        self.clear_results()
        self.query.clear()
        self.status.setText(tr("{} — обновляю погоду…").format(place["city"]))
        self.refresh_all()
        self.load()

    def set_source(self, name):
        cfg = config.section("weather")
        if self.W.current_source(cfg) == name:
            return
        cfg["source"] = name
        config.save()
        self.status.setText(tr("обновляю погоду…"))
        self.refresh_all()
        self.load()

    def refresh_all(self):
        """Виджеты погоды на столе — обновить; сводку для острова — тоже, даже если виджета «Погода» на столе нет."""
        for w in activity.widgets():
            for name in ("refresh", "refresh_weather"):
                if w.key in ("weather", "meteoclock", "sun", "air") and hasattr(w, name):
                    getattr(w, name)()
        update_snapshot(lambda: self.fetched.emit(None))


def update_snapshot(done=None):
    """Погода для острова без виджета: скачать для выбранного места и записать weather_now.json / weather_alert.json.
    Фоновый поток; done() — по окончании (из него же)."""
    from widgets import weather as W

    def work():
        data = W.fetch(dict(config.section("weather")))
        if "error" not in data:
            try:
                now = W.now_values(data)
                W.save_now(data, now)
                W.save_alert(W.weather_alert(data))
            except (KeyError, TypeError, ValueError, IndexError):
                pass
        if done:
            try:
                done()
            except RuntimeError:
                pass
    threading.Thread(target=work, daemon=True).start()


class ThemeCard(QAbstractButton):
    """Карточка темы: мини-виджет в её стекле, кромке и акценте; выбранная — с галочкой."""
    W, H = 232, 168

    def __init__(self, skin_id):
        super().__init__()
        self.skin_id = skin_id
        # ширина — по окну: карточки делят ряд поровну (без пустоты справа); высота постоянная
        self.setFixedHeight(self.H)
        self.setMinimumWidth(self.W)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
        self.setCursor(Qt.PointingHandCursor)
        s = skins.SKINS[skin_id]
        self.setToolTip(f"{s['name']} — {s['sub']}")
        self.hover = False

    def enterEvent(self, event):
        self.hover = True
        self.update()

    def leaveEvent(self, event):
        self.hover = False
        self.update()

    def paintEvent(self, event):
        """Карточка — готовой картинкой: при перелистывании вкладки (анимация) её рисуют каждый кадр,
        а меняется она только от темы, выбора и наведения."""
        dpr = self.devicePixelRatioF()
        key = (skins.version, skins.current_id() == self.skin_id, self.hover, dpr, self.width(),
               self.palette().windowText().color().rgba())
        if getattr(self, "_pix_key", None) != key:
            self._pix_key = key
            pix = QPixmap(int(self.width() * dpr), int(self.H * dpr))
            pix.setDevicePixelRatio(dpr)
            pix.fill(Qt.transparent)
            p = QPainter(pix)
            self._paint(p)
            p.end()
            self._pix = pix
        p = QPainter(self)
        p.drawPixmap(0, 0, self._pix)
        p.end()

    def _paint(self, p):
        tint, k, rim, glow, acc, acc2, dark = skins.preview(self.skin_id)
        s = skins.SKINS[self.skin_id]
        chosen = skins.current_id() == self.skin_id
        p.setRenderHints(QPainter.Antialiasing | QPainter.TextAntialiasing)
        W = self.width()
        box = QRectF(8, 8, W - 16, 102)
        ox = box.left() + (box.width() - (self.W - 16)) / 2  # мини-виджет — по центру стекла любой ширины
        path = QPainterPath()
        path.addRoundedRect(box, 18, 18)
        custom = self.skin_id == "custom"
        spec = skins._custom or skins.custom_spec()
        if custom and spec["glow"]:  # своя тема: свечение в её раскладке (слева/справа, сверху/снизу, крест)
            M = 8  # ореол — в поле вокруг стекла (8 точек), на подпись снизу не заходит
            shape = QPainterPath()
            shape.addRoundedRect(QRectF(0, 0, box.width(), box.height()), 18, 18)
            img = skins.glow_image(shape, box.width(), box.height(), M, None, None, strength=0.8, spread=3,
                                   res=2 * p.device().devicePixelRatioF(), layout=skins.glow_layout(force=True))
            p.drawImage(QRectF(box.left() - M, box.top() - M, box.width() + 2 * M, box.height() + 2 * M), img)
            glow = (QColor(255, 255, 255), QColor(255, 255, 255))  # дальше — как у тем со свечением (кромка ярче)
        elif glow is not None:  # свечение «Неона»
            p.setBrush(Qt.NoBrush)
            for i in range(5):
                d = 1 + i * 1.4
                r = box.adjusted(-d, -d, d, d)
                p.setPen(skins.glow_pen(r, glow[0], glow[1], 150 * (1 - i / 5) ** 1.6))
                p.drawRoundedRect(r, 18 + d, 18 + d)
        # стекло: тёмная основа + оттенок темы
        p.fillPath(path, QColor(18, 19, 26, 200) if dark else QColor(40, 44, 54, 150))
        if tint is not None:
            if isinstance(tint, tuple):
                g = QLinearGradient(box.topLeft(), box.bottomRight())
                c1, c2 = QColor(tint[0]), QColor(tint[1])
                c1.setAlphaF(k)
                c2.setAlphaF(k)
                g.setColorAt(0, c1)
                g.setColorAt(1, c2)
                p.fillPath(path, g)
            else:
                c = QColor(tint)
                c.setAlphaF(min(1.0, k + 0.1))
                p.fillPath(path, c)
        if custom:
            p.fillPath(path, skins.qt_gradient(spec["fill"], box, skins.FILL_MAX))
        # объём стекла, как у настоящих виджетов (ColorOS 17): свет у края, ярче в углах по диагонали.
        # Блика сверху больше нет — его убрали и у виджетов
        skins.bevel(p, path, box, dark, 0.7)
        if custom:
            rg = skins.qt_gradient(spec["rim"], box)
        else:
            rg = QLinearGradient(box.topLeft(), box.bottomLeft())
            for at, c in ((0, rim[0]), (1, rim[1])):
                c = QColor(c)
                c.setAlpha(240 if glow is not None else 150 if c.alpha() == 255 else c.alpha())
                rg.setColorAt(at, c)
        p.setPen(QPen(rg, 1.8 if glow is not None else 1.0))
        p.setBrush(Qt.NoBrush)
        p.drawPath(path)
        if s.get("lights"):  # гирлянда «Ёлки» — в карточке неподвижная
            skins.paint_lights(p, box, 18, 0, spacing=20.0, size=0.75, palette=s.get("lights"))
        # мини-виджет: кольцо акцента, время, кнопка-пилюля
        c = QPointF(ox + 50, box.center().y())
        R = 30
        p.setPen(QPen(QColor(255, 255, 255, 40), 7, Qt.SolidLine, Qt.RoundCap))
        p.drawEllipse(c, R, R)
        ring = QConicalGradient(c, 90)
        ring.setColorAt(0, acc2)
        ring.setColorAt(1, acc)
        p.setPen(QPen(ring, 7, Qt.SolidLine, Qt.RoundCap))
        p.drawArc(QRectF(c.x() - R, c.y() - R, 2 * R, 2 * R), 90 * 16, -250 * 16)
        f = QFont("Bahnschrift SemiBold")
        f.setPixelSize(30)
        p.setFont(f)
        p.setPen(QColor(245, 246, 251))
        p.drawText(QRectF(ox + 96, box.top() + 12, 120, 40), Qt.AlignLeft | Qt.AlignVCenter, "07:30")
        pill = QRectF(ox + 98, box.top() + 58, 92, 26)
        p.setPen(Qt.NoPen)
        p.setBrush(acc)
        p.drawRoundedRect(pill, 13, 13)
        pill_path = QPainterPath()
        pill_path.addRoundedRect(pill, 13, 13)
        skins.bevel(p, pill_path, pill, dark, 0.35)  # кнопка — тоже с кромкой, как кнопки виджетов
        f = QFont("Segoe UI Semibold")
        f.setPixelSize(12)
        p.setFont(f)
        p.setPen(QColor(255, 255, 255) if acc.lightness() < 170 else QColor(20, 20, 24))
        p.drawText(pill, Qt.AlignCenter, tr("кнопка"))
        # подпись
        fg = QColor(self.palette().windowText().color())
        f = QFont("Segoe UI Semibold")
        f.setPixelSize(15)
        p.setFont(f)
        p.setPen(fg)
        p.drawText(QRectF(12, 116, W - 50, 22), Qt.AlignLeft | Qt.AlignVCenter, s["name"])
        f = QFont("Segoe UI")
        f.setPixelSize(12)
        p.setFont(f)
        fg.setAlpha(150)
        p.setPen(fg)
        p.drawText(QRectF(12, 138, W - 24, 20), Qt.AlignLeft | Qt.AlignVCenter, s["sub"])
        if chosen or self.hover:  # выбранная — обводка акцентом, под мышью — лёгкая
            pen = QColor(skins.ACCENT) if chosen else QColor(255, 255, 255, 70)
            p.setPen(QPen(pen, 2.2 if chosen else 1.2))
            p.setBrush(Qt.NoBrush)
            p.drawRoundedRect(QRectF(1.5, 1.5, W - 3, self.H - 3), 22, 22)
        if chosen:
            dot = QPointF(W - 24, 127)
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(skins.ACCENT))
            p.drawEllipse(dot, 11, 11)
            tick = QPainterPath(QPointF(dot.x() - 5, dot.y()))
            tick.lineTo(dot.x() - 1.5, dot.y() + 3.5)
            tick.lineTo(dot.x() + 5, dot.y() - 3.5)
            p.setPen(QPen(QColor(255, 255, 255), 2.2, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            p.setBrush(Qt.NoBrush)
            p.drawPath(tick)


class ThemesPage(QWidget):
    """Темы оформления: одна кнопка меняет стекло, кромку и акцент у всех виджетов, каталога и острова."""

    def __init__(self, Segmented, PillButton):
        super().__init__()
        self.setAttribute(Qt.WA_TranslucentBackground)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)
        card = GlassFrame(objectName="card")
        box = QVBoxLayout(card)
        box.setContentsMargins(20, 16, 20, 18)
        box.setSpacing(10)
        head = QLabel(tr("Тема оформления"))
        head.setStyleSheet("font-size: 16px; font-weight: 600;")
        box.addWidget(head)
        sub = QLabel(tr("Меняет стекло, кромку и цвет кнопок сразу у всех виджетов и у острова. "
                        "Liquid — как было до тем; «Авто» берёт цвет из обоев."), objectName="dim", wordWrap=True)
        sub.setStyleSheet("font-size: 12px;")
        box.addWidget(sub)
        grid = QGridLayout()
        grid.setHorizontalSpacing(14)
        grid.setVerticalSpacing(14)
        self.cards = []
        for i, sid in enumerate(skins.ORDER):
            c = ThemeCard(sid)
            c.clicked.connect(lambda _=False, s=sid: self.choose(s))
            grid.addWidget(c, i // 4, i % 4)
            self.cards.append(c)
        for col in range(4):
            grid.setColumnStretch(col, 1)
        box.addLayout(grid)
        # размер свечения у встроенных тем со свечением («Неон»); у своей темы такой же ползунок — в редакторе
        self.glow_row = QWidget()
        gr = QHBoxLayout(self.glow_row)
        gr.setContentsMargins(0, 6, 0, 0)
        gr.setSpacing(10)
        glow_lbl = QLabel(tr("Размер свечения"), objectName="dim")
        glow_lbl.setStyleSheet("font-size: 12px;")
        self.glow_size = QSlider(Qt.Horizontal, minimum=0, maximum=100, singleStep=5, pageStep=10)
        self.glow_size.setFixedWidth(200)
        self.glow_size.setToolTip(tr("Меньше — тонкий ореол у самой кромки, больше — широкое яркое свечение"))
        self.glow_size_val = QLabel("", objectName="dim")
        self.glow_size_val.setStyleSheet("font-size: 12px;")
        self.glow_size_val.setFixedWidth(40)
        self.glow_size.valueChanged.connect(self._glow_size)
        gr.addWidget(glow_lbl)
        gr.addWidget(self.glow_size)
        gr.addWidget(self.glow_size_val)
        gr.addStretch()
        box.addWidget(self.glow_row)
        lay.addWidget(card)
        # своя тема: редактор под сеткой — виден, когда выбрана «Кастомная»
        self.editor = theme_editor.CustomThemeEditor(Segmented, PillButton, self.set_custom)
        self.editor.load(config.section("app").get("custom_skin"))
        lay.addWidget(self.editor)
        self.editor.setVisible(skins.current_id() == "custom")
        lay.addStretch()
        self.sync_glow()

    def sync_glow(self):
        """Ползунок свечения — только у встроенной темы со свечением, со значением именно этой темы."""
        sid = skins.current_id()
        show = sid != "custom" and skins.has_glow(sid)
        self.glow_row.setVisible(show)
        if show:
            v = skins.glow_size_of(config.section("app"), sid)
            self.glow_size.blockSignals(True)
            self.glow_size.setValue(v)
            self.glow_size.blockSignals(False)
            self.glow_size_val.setText(f"{v}%")

    def _glow_size(self, v):
        self.glow_size_val.setText(f"{v}%")
        set_glow_size(skins.current_id(), v)
        for c in self.cards:
            c.update()

    def set_custom(self, spec):
        set_custom(spec)
        for c in self.cards:
            c.update()

    def choose(self, sid):
        if sid != skins.current_id():
            set_skin(sid)
        for c in self.cards:
            c.update()
        self.editor.setVisible(sid == "custom")
        self.sync_glow()

    def showEvent(self, event):
        super().showEvent(event)
        for c in self.cards:  # тему могли сменить из меню виджета или трея
            c.update()
        self.editor.setVisible(skins.current_id() == "custom")
        self.sync_glow()


# ---------------------------------------------------------------- моды

def _lang_en():
    import lang
    return lang.LANG != "ru"  # у модов только русский и английский


def _esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("'", "&#39;")


class ModRow(QFrame):
    """Один мод в списке: значок, название и версия, автор, описание, кнопки и переключатель."""

    def __init__(self, page, Switch, PillButton, e, inst, online):
        super().__init__()
        import icons
        import mods
        self.setAttribute(Qt.WA_TranslucentBackground)
        mid = e["id"]
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 8, 0, 8)
        lay.setSpacing(14)
        key = f"mod_{mid}"
        if e.get("tile"):
            icons.TILES.setdefault(key, tuple(e["tile"]))
        icons.MOD_LETTERS.setdefault(key, (e["name_en"] if _lang_en() and e.get("name_en") else e["name"])[:1].upper())
        if inst and inst.get("icon"):
            import mods as _m
            icons.MOD_ICONS.setdefault(key, os.path.join(_m.STORE, mid, *inst["icon"].split("/")))
        ic = QLabel()
        ic.setPixmap(icons.app_icon(key, 44))
        ic.setFixedSize(44, 44)
        lay.addWidget(ic, alignment=Qt.AlignTop)
        text = QVBoxLayout()
        text.setSpacing(3)
        en = _lang_en()
        name = e["name_en"] if en and e.get("name_en") else e["name"]
        ver = inst["version"] if inst else e["version"]
        head = QLabel(f"<b>{_esc(name)}</b>&nbsp;&nbsp;<span style='font-size:12px'>{_esc(ver)}</span>")
        head.setStyleSheet("font-size: 14px;")
        text.addWidget(head)
        author = _esc(e["author"])
        if e.get("author_url"):
            author = f"<a href='{_esc(e['author_url'])}' style='color:{skins.ACCENT.name()}'>{author}</a>"
        by = QLabel(tr("Автор: ") + author, objectName="dim", openExternalLinks=True)
        by.setStyleSheet("font-size: 12px;")
        text.addWidget(by)
        desc = e["description_en"] if en and e.get("description_en") else e.get("description", "")
        if desc:
            d = QLabel(desc, objectName="dim", wordWrap=True)
            d.setStyleSheet("font-size: 12px;")
            text.addWidget(d)
        notes = []
        if inst and inst.get("source") == "local":
            notes.append((tr("Поставлен из папки — не из каталога Liquid Desktop"), False))
        if inst and online and mods.newer(online["version"], inst["version"]):
            notes.append((tr("Есть обновление: {}").format(online["version"]), False))
        if e["api"] > mods.API:
            notes.append((tr("Нужна более новая версия Liquid Desktop"), True))
        if mid in mods.errors:
            notes.append((tr("Ошибка: {}").format(mods.errors[mid]), True))
        for n, bad in notes:
            q = QLabel(n, wordWrap=True)
            q.setStyleSheet("font-size: 12px; color: #ff6b6b;" if bad else
                            f"font-size: 12px; color: {skins.ACCENT.name()};")
            text.addWidget(q)
        lay.addLayout(text, 1)
        side = QHBoxLayout()
        side.setSpacing(10)
        if online and online["api"] <= mods.API and (not inst or inst.get("source") == "local"
                                                      or mods.newer(online["version"], inst["version"])):
            b = PillButton(tr("Обновить") if inst else tr("Установить"))
            b.setToolTip(tr("Скачать мод с GitHub Liquid Desktop; каждый файл сверяется с проверенным"))
            b.clicked.connect(lambda: page.install(online))
            side.addWidget(b)
        if inst:
            rm = PillButton(tr("Удалить"))
            rm.setToolTip(tr("Убрать мод с компьютера (его настройки останутся)"))
            rm.clicked.connect(lambda: page.remove(mid))
            side.addWidget(rm)
            sw = Switch()
            sw.setToolTip(tr("Включить мод: его виджет сразу появится в каталоге"))
            sw.set_quiet(mods.is_enabled(mid))
            sw.toggled.connect(lambda on: page.enable(mid, on))
            side.addWidget(sw)
        lay.addLayout(side)


class BuiltinModRow(QFrame):
    """Встроенный мод (уже внутри программы, ставить не надо): значок, название, автор, описание, переключатель.
    Включается сразу, без перезапуска. Сейчас такой один — «Желе» (jelly.py)."""

    def __init__(self, Switch, mod, Segmented=None):
        super().__init__()
        import icons
        self.setAttribute(Qt.WA_TranslucentBackground)
        en = _lang_en()
        name = mod.NAME_EN if en else mod.NAME
        key = f"mod_{mod.ID}"
        icons.TILES.setdefault(key, ("#FF7AD9", "#8B5CFF"))
        icons.MOD_LETTERS.setdefault(key, name[:1].upper())
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 8, 0, 8)
        lay.setSpacing(14)
        ic = QLabel()
        ic.setPixmap(icons.app_icon(key, 44))
        ic.setFixedSize(44, 44)
        lay.addWidget(ic, alignment=Qt.AlignTop)
        text = QVBoxLayout()
        text.setSpacing(3)
        head = QLabel(f"<b>{_esc(name)}</b>&nbsp;&nbsp;<span style='font-size:12px'>{_esc(tr('мод'))}</span>")
        head.setStyleSheet("font-size: 14px;")
        text.addWidget(head)
        author = _esc(mod.AUTHOR)
        if mod.AUTHOR_URL:
            author = f"<a href='{_esc(mod.AUTHOR_URL)}' style='color:{skins.ACCENT.name()}'>{author}</a>"
        by = QLabel(tr("Автор: ") + author, objectName="dim", openExternalLinks=True)
        by.setStyleSheet("font-size: 12px;")
        text.addWidget(by)
        d = QLabel(mod.DESCRIPTION_EN if en else mod.DESCRIPTION, objectName="dim", wordWrap=True)
        d.setStyleSheet("font-size: 12px;")
        text.addWidget(d)
        note = QLabel(tr("Встроен в Liquid Desktop — включается сразу, без перезапуска"), wordWrap=True)
        note.setStyleSheet(f"font-size: 12px; color: {skins.ACCENT.name()};")
        text.addWidget(note)
        lay.addLayout(text, 1)
        if Segmented is not None and getattr(mod, "VERSIONS", None):  # у мода несколько версий — выбор
            ver = Segmented(list(mod.VERSIONS), mod.engine())
            ver.setToolTip(tr(mod.VERSIONS_TIP))
            ver.changed.connect(mod.set_engine)
            lay.addWidget(ver, alignment=Qt.AlignVCenter)
            lay.addSpacing(6)
        sw = Switch()
        sw.setToolTip(tr("Включить или выключить мод"))
        sw.set_quiet(mod.enabled())
        # держим mod у себя: у Блокбаста это временный _BuiltinEntry, и без ссылки Python его удалял —
        # подписка пропадала, тумблер щёлкал вхолостую, мод не выключался (тестер Диар, 27.11.2026)
        self.mod = mod
        sw.toggled.connect(mod.set_enabled)
        lay.addWidget(sw, alignment=Qt.AlignVCenter)


class _BuiltinEntry:
    """Мод из bundled_mods/ в виде, который понимает BuiltinModRow (как модуль jelly)."""

    def __init__(self, page, mid, e):
        import icons
        self.page, self.ID = page, mid
        self.NAME, self.NAME_EN = e["name"], e["name_en"] or e["name"]
        self.DESCRIPTION, self.DESCRIPTION_EN = e["description"], e["description_en"] or e["description"]
        self.AUTHOR, self.AUTHOR_URL = e["author"], e["author_url"]
        if e["tile"]:
            icons.TILES[f"mod_{mid}"] = tuple(e["tile"])

    def enabled(self):
        import mods
        return mods.is_enabled(self.ID)

    def set_enabled(self, on):
        self.page.enable(self.ID, bool(on))


class ModsPage(QWidget):
    """Моды: дополнения от сообщества. Список — с GitHub автора, каждый файл сверяется по sha256.
    Поставить / включить / выключить — виджет мода сразу появляется в каталоге или пропадает (on_change)."""
    got_index = Signal(object)
    installed_one = Signal(object)

    def __init__(self, Switch, PillButton, on_change, Segmented=None):
        super().__init__()
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.Switch, self.PillButton, self.on_change = Switch, PillButton, on_change
        self.Segmented = Segmented  # выбор версии у встроенного мода (желе 0.1 / 0.2)
        self.online = None   # список с GitHub (None — ещё не загружали)
        self.busy = False
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)
        card = GlassFrame(objectName="card")
        box = QVBoxLayout(card)
        box.setContentsMargins(20, 16, 20, 18)
        box.setSpacing(10)
        head = QLabel(tr("Каталог модов"))
        head.setStyleSheet("font-size: 16px; font-weight: 600;")
        box.addWidget(head)
        sub = QLabel(tr("Дополнения от сообщества. Каждый мод проверил автор Liquid Desktop, скачивается он "
                        "только с GitHub проекта, и каждый файл сверяется с проверенным. Свой мод или идею — "
                        "присылай автору."), objectName="dim", wordWrap=True)
        sub.setStyleSheet("font-size: 12px;")
        box.addWidget(sub)
        row = QHBoxLayout()
        row.setSpacing(10)
        self.refresh_btn = PillButton(tr("Проверить моды"))
        self.refresh_btn.setToolTip(tr("Загрузить свежий список модов с GitHub Liquid Desktop"))
        self.refresh_btn.clicked.connect(self.refresh)
        row.addWidget(self.refresh_btn)
        local = PillButton(tr("Поставить из папки…"))
        local.setToolTip(tr("Для проверки присланного мода до публикации: папка с mod.json и кодом мода.\n"
                            "Ставь только то, что сам проверил — мод работает как часть программы."))
        local.clicked.connect(self.pick_local)
        row.addWidget(local)
        row.addStretch()
        box.addLayout(row)
        self.status = QLabel("", objectName="dim", wordWrap=True)
        self.status.setStyleSheet("font-size: 12px;")
        box.addWidget(self.status)
        lay.addWidget(card)
        # встроенные моды — уже в программе, только включить
        import jelly
        built = GlassFrame(objectName="card")
        bl = QVBoxLayout(built)
        bl.setContentsMargins(20, 14, 20, 12)
        bl.setSpacing(0)
        bh = QLabel(tr("Встроенные моды"))
        bh.setStyleSheet("font-size: 15px; font-weight: 600; padding-bottom: 4px;")
        bl.addWidget(bh)
        bl.addWidget(BuiltinModRow(Switch, jelly, self.Segmented))
        import mods
        for mid, e in mods.builtin().items():  # моды, которые идут внутри программы (Блокбаст)
            line = QFrame()
            line.setFixedHeight(1)
            line.setStyleSheet("background: rgba(128,128,128,40);")
            bl.addWidget(line)
            bl.addWidget(BuiltinModRow(Switch, _BuiltinEntry(self, mid, e)))
        lay.addWidget(built)
        self.list_card = GlassFrame(objectName="card")
        self.list = QVBoxLayout(self.list_card)
        self.list.setContentsMargins(20, 10, 20, 12)
        self.list.setSpacing(0)
        lay.addWidget(self.list_card)
        lay.addStretch()
        self.got_index.connect(self.on_index)
        self.installed_one.connect(self.on_installed)
        self.render()

    def showEvent(self, event):
        super().showEvent(event)
        if self.online is None and not self.busy:
            self.refresh()

    # ---------- данные

    def refresh(self):
        if self.busy:
            return
        self.busy = True
        self.status.setText(tr("Загружаю список модов…"))

        def work():
            import mods
            try:
                res = mods.fetch_index()
            except Exception as err:
                applog.error("sections.ModsPage.refresh", err)
                res = err
            try:
                self.got_index.emit(res)
            except RuntimeError:
                pass
        threading.Thread(target=work, daemon=True, name="mods-index").start()

    def on_index(self, res):
        self.busy = False
        if isinstance(res, Exception):
            self.status.setText(tr("Не удалось загрузить список модов — нет интернета или GitHub недоступен."))
            if self.online is None:
                self.online = []
        else:
            self.online = res
            # встроенные (уже внутри программы) в список «Каталог» не попадают — и в счёт тоже: было
            # «Модов в каталоге: 1» рядом с «Каталог: пока пусто» (08.12.2026)
            import mods
            n = len([e for e in res if e["id"] not in mods.builtin()])
            self.status.setText(tr("Модов в каталоге: {}").format(n) if n else
                                tr("В каталоге пока нет модов — скоро появятся."))
        self.render()

    def install(self, entry):
        if self.busy:
            return
        self.busy = True
        self.status.setText(tr("Ставлю «{}»…").format(entry["name"]))

        def work():
            import mods
            err = mods.install(entry)
            try:
                self.installed_one.emit((entry, err))
            except RuntimeError:
                pass
        threading.Thread(target=work, daemon=True, name="mods-install").start()

    def on_installed(self, res):
        import mods
        entry, err = res
        self.busy = False
        if err:
            self.status.setText(tr("«{}» не поставлен: {}").format(entry["name"], err))
        else:
            mods.set_enabled(entry["id"], True)
            err = self.apply(entry["id"])
            self.status.setText(tr("«{}» не загрузился: {}").format(entry["name"], err) if err else
                                tr("«{}» поставлен и включён — он уже в каталоге виджетов.").format(entry["name"]))
        self.render()

    def pick_local(self):
        import mods
        from PySide6.QtWidgets import QFileDialog
        folder = QFileDialog.getExistingDirectory(None, tr("Папка мода (с mod.json)"))
        if not folder:
            return
        mid, err = mods.install_local(folder)
        if err:
            self.status.setText(tr("Мод из папки не поставлен: {}").format(err))
        else:
            mods.set_enabled(mid, True)
            err = self.apply(mid)
            self.status.setText(tr("Мод «{}» не загрузился: {}").format(mid, err) if err else
                                tr("Мод «{}» поставлен из папки и включён — он уже в каталоге виджетов.").format(mid))
        self.render()

    def remove(self, mid):
        import mods
        mods.remove(mid)
        self.apply(mid)
        self.status.setText(tr("Мод удалён."))
        self.render()

    def enable(self, mid, on):
        import mods
        mods.set_enabled(mid, on)
        err = self.apply(mid)
        if err:  # список перерисовать только с ошибкой: иначе тумблер пропадёт посреди своей анимации
            self.status.setText(tr("Мод не загрузился: {}").format(err))
            self.render()

    def apply(self, mid):
        """Каталог виджетов — под новое состояние мода сразу. -> текст ошибки или None."""
        try:
            return self.on_change(mid)
        except Exception as err:
            applog.error("sections.ModsPage.apply", err)
            return str(err) or type(err).__name__

    # ---------- список

    def render(self):
        import mods
        while self.list.count():
            item = self.list.takeAt(0)
            w = item.widget()
            if w is not None:
                w.setParent(None)
                w.deleteLater()
        have = mods.installed()
        inside = mods.builtin()  # встроенные — в своей карточке выше, в списке их нет
        online = {e["id"]: e for e in (self.online or []) if e["id"] not in inside}
        ids = list(online) + [m for m in have if m not in online]
        if not ids:
            empty = QLabel(tr("Пока пусто.") if self.online is not None else tr("Загружаю…"), objectName="dim")
            empty.setStyleSheet("font-size: 13px; padding: 8px 0;")
            self.list.addWidget(empty)
            return
        for i, mid in enumerate(ids):
            if i:
                line = QFrame()
                line.setFixedHeight(1)
                line.setStyleSheet("background: rgba(128,128,128,40);")
                self.list.addWidget(line)
            inst = have.get(mid)
            self.list.addWidget(ModRow(self, self.Switch, self.PillButton, online.get(mid) or inst, inst,
                                       online.get(mid)))
