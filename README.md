<div align="center">

# Liquid Desktop

**Glass desktop widgets and a Dynamic Island for Windows**
**Стеклянные виджеты рабочего стола и «Динамический остров» для Windows**

![status](https://img.shields.io/badge/status-beta-000000?style=flat-square)
![platform](https://img.shields.io/badge/Windows-10%20%7C%2011-ffffff?style=flat-square&labelColor=000000)
![rust](https://img.shields.io/badge/Rust-ffffff?style=flat-square&logo=rust&logoColor=ffffff&labelColor=000000)
![license](https://img.shields.io/badge/license-MIT-000000?style=flat-square)

[English](#english) · [Русский](#русский)

[![Telegram](https://img.shields.io/badge/Telegram-Liquid__Desktop-ffffff?style=flat-square&logo=telegram&labelColor=000000)](https://t.me/Liquid_Desktop)

Found a bug or have an idea — write in [Telegram](https://t.me/Liquid_Desktop) · Нашёл баг или есть идея — пиши в [Telegram](https://t.me/Liquid_Desktop)

Like the project? [Support the author on Boosty](https://boosty.to/liquiddesktop) · Нравится проект? [Поддержать автора на Boosty](https://boosty.to/liquiddesktop)

⭐ If you like the project, star it — it really helps · Нравится проект — поставь звезду, это очень помогает

<img src="screenshots/demo.gif" width="300" alt="Liquid Desktop: glass widgets scrolling, Dynamic Island with music">

<img src="screenshots/widgets_dark_en.png" width="49%"> <img src="screenshots/widgets_light_en.png" width="49%">

<img src="screenshots/island_dark_en.png" width="80%">

<img src="screenshots/settings_en.png" width="100%" alt="One settings window: Widgets, Island and Weather tabs">

<img src="screenshots/claude_en.png" width="80%" alt="Claude widget: what Claude Code is doing right now">

</div>

> [!WARNING]
> **Beta version.** The main features are done and tested — bugs are still possible, please report them.
> **Бета-версия.** Основное готово и проверено — баги ещё возможны, сообщайте о них.

---

## English

Liquid Desktop is one small open-source program written in Rust (source — [`rust`](rust)). Up to 0.5.4 it was two
Python apps; their source stays in `desktop-widgets` and `dynamic-island`. Inside there are:

- **Desktop Widgets** — 34 widgets with live liquid glass:
  clock, weather clock, analog clock, weather, air quality, calendar, world clock, sun, moon, progress of the
  day/week/month, countdown, timer, stopwatch, pomodoro, breathing, water, habits, to-do, notes, clipboard,
  calculator, dice, photo, GIF, player and lyrics (Spotify, YouTube Music, Yandex Music), system, processes, network,
  GPU (NVIDIA, AMD, Intel), ping, sound, currency, quick buttons, and **Claude** — a pixel pet that shows what
  Claude Code is doing right now (right click → **Connect to Claude Code** adds hooks to
  `~/.claude/settings.json`; a backup copy is saved next to it, and uninstalling removes the hooks).
- **Dynamic Island** — a glass capsule at the top of the main screen. It appears only when
  something is going on: music (with ⏮ ⏯ ⏭ right in the capsule), a timer, a pomodoro, rain or snow coming soon,
  volume changes, "copied", Caps Lock, audio device switch. Hover it to expand into a card with controls.
- **AI assistants on the island** — the island shows what **Claude Code**, **Codex** or **Antigravity** is doing:
  thinking, editing `App.tsx`, running `npm test`, waiting for your answer, done. Turn each one on in the widgets
  window → **Island** tab → **AI assistants**: it adds hooks to the assistant's own settings
  (`~/.claude/settings.json`, `~/.codex/hooks.json`, `~/.gemini/config/hooks.json`); the old file is kept as a backup,
  other hooks are left alone. The hook passes only the state and a file name — no chat text, no file contents.
  Codex asks you to approve a new hook once: run `/hooks` in Codex.
- **One settings window** — the widgets window has tabs: **Widgets** (turn widgets on and off), **Island**, **Weather**
  (find your city or village by name, choose the weather site), **Themes** and **Mods**; the gear opens the settings:
  startup, glass, language and your own **API keys** (Spotify, Yandex Weather, OpenWeatherMap). The selection flows between the tabs like a drop of liquid.
- **Found a bug?** Click the **bug** button at the top of the widgets window: it opens our Telegram channel
  [t.me/Liquid_Desktop](https://t.me/Liquid_Desktop) — write in the comments what happened. News and updates are
  posted there too.
- **Small extras** — **Report a bug** in the tray opens a ready-made GitHub issue (version, Windows, the last
  error; your user name and paths are removed); **Game mode** pauses the widgets while a game or video is full
  screen; updates install in one click from the tray.

### Quick start — no Python needed

1. Open [**Releases**](https://github.com/Hirtou/liquid-desktop/releases/latest) and download **`LiquidDesktop-setup.exe`** (~4 MB).
2. Run it. No admin rights needed: it installs into your user folder and adds **Liquid Desktop** to the Start menu.
   If Windows SmartScreen asks, click **More info → Run anyway** (the installer is not signed).
3. Right after install the widgets window and the Dynamic Island start by themselves — no extra clicks.
   The **Start with Windows** checkboxes (widgets and island) are ticked by default.

**Updates:** when a new build is out, a Windows notification says which version, a blue **Install update** button
appears at the top of the widgets window (and in the tray menu) — one click, your widgets and settings stay. **Uninstall:** Windows Settings → Apps → Liquid Desktop.

Prefer no installer? Download **`LiquidDesktop-portable-win64.zip`** instead, unpack it anywhere and
double-click **`Start widgets.bat`** / **`Start Dynamic Island.bat`**. To remove it, quit both apps and delete the folder.

### Build from source

Windows 10 or 11 and [Rust](https://rustup.rs): `cd rust`, then `cargo build --release`. Details — [rust/README.md](rust/README.md).

The old Python version still runs from source: open `desktop-widgets` or `dynamic-island` and double-click `run.bat`
(needs [Python 3.12](https://www.python.org/downloads/)). It no longer gets new features.

### Where things are

| What | Where |
|---|---|
| Turn widgets on/off, glass settings, theme | Widgets window, **Widgets** tab (tray icon → **Open**) |
| Island: look, glass, language | Widgets window, **Island** tab |
| City / village and weather site | Widgets window, **Weather** tab (search by name) |
| Language (English / Русский / Українська / Español) | Gear → **App** |
| Start with Windows | Gear → **Startup and behavior** |
| Your own API keys (Spotify, weather sites) | Gear → **API keys** |
| Settings of one widget (size, layout, city…) | Right-click the widget |
| Hide / show the island | **Ctrl+Alt+I** (change in `dynamic-island/config.json` → `"hotkey"`) |
| Turn the island off completely (keep only widgets, e.g. to use another island app) | **Island** tab → **Dynamic Island** switch: it closes and no longer starts with Windows |
| Claude Code / Codex / Antigravity on the island | **Island** tab → **AI assistants** |
| Volume | Mouse wheel over the island |
| Spotify "like" button (optional) | Right-click the Player → sign in (needs your own free Client ID from developer.spotify.com — put it in Gear → **API keys**) |
| Weather source | Right-click Weather → **Weather source**: Open-Meteo (default, no key), MET Norway (yr.no, no key), Yandex Weather or OpenWeatherMap (your own key). If a site doesn't answer, the weather comes from another one |

Your settings are saved next to the program (`config.json` in each folder and `state.json`). They stay on your computer.

### Known limitations (beta)

- Windows only. The GPU widget reads NVIDIA cards from the driver, AMD Radeon and Intel through Windows itself
  (temperature shows up when the driver reports it; integrated graphics often does not).
- Community mods written in Python don't run in the Rust version; Jelly, Block Blast and Flappy Bird are built in.
- Checked on Windows 11 and on a clean Windows 10 22H2. If you see a yellow line at the edge of the screen in 0.5.6 or newer, tell us.
- The island is shown on the main monitor only.
- The island hides itself from screen capture to see what's under the glass; for screenshots
  it shows up automatically on PrtSc / Win+Shift+S.

### Building the installer and the portable zip

`py -3.12 rust\release\build.py` (needs Rust, Python 3.12 and [Inno Setup 6](https://jrsoftware.org/isinfo.php):
`winget install JRSoftware.InnoSetup`) → `rust\release\build`: the installer, the zip and `version.json`
(upload all three to the release — the installed app compares `version.json` to offer updates).

### License

[MIT](LICENSE) — free to use, change and share. Contributions and bug reports are welcome.
Author: [Hirtou](https://github.com/Hirtou). If you share a copy or your own version, keep the [LICENSE](LICENSE) file with the author line.

---

## Русский

Liquid Desktop — небольшая программа с открытым исходным кодом на Rust (исходники — [`rust`](rust)). До 0.5.4 это были
две программы на Python, их исходники остаются в `desktop-widgets` и `dynamic-island`. Внутри:

- **Виджеты** — 34 виджета с живым жидким стеклом:
  часы, метеочасы, циферблат, погода, воздух, календарь, мировое время, солнце, луна, прогресс дня/недели/месяца,
  отсчёт, таймер, секундомер, помидор, дыхание, вода, привычки, дела, заметки, буфер, калькулятор, кубик, фото,
  плеер и слова песни (Spotify, YouTube Music, Яндекс Музыка), система, процессы, сеть, видеокарта (NVIDIA, AMD, Intel), пинг, звук,
  курсы валют, быстрые кнопки и **Клод** — пиксельный зверёк, который показывает, чем сейчас занят
  Claude Code (правый клик → **Подключить к Claude Code** добавляет хуки в `~/.claude/settings.json`;
  прежний файл сохраняется копией рядом, при удалении программы хуки убираются).
- **Динамический остров** — стеклянная капсула вверху главного экрана. Появляется, только
  когда что-то происходит: музыка (с ⏮ ⏯ ⏭ прямо в капсуле), таймер, помидор, скоро дождь или снег, громкость,
  «скопировано», Caps Lock, смена устройства звука. Наведи мышь — раскроется карточкой с кнопками.
- **AI-помощники на острове** — остров показывает, чем занят **Claude Code**, **Codex** или **Antigravity**:
  думает, правит `App.tsx`, запускает `npm test`, ждёт твоего ответа, готово. Включается для каждого в окне виджетов →
  вкладка **Остров** → **AI-помощники**: в настройки помощника добавляются хуки (`~/.claude/settings.json`,
  `~/.codex/hooks.json`, `~/.gemini/config/hooks.json`); прежний файл сохраняется копией, чужие хуки не трогаются.
  Хук передаёт только состояние и имя файла — без текста разговора и содержимого файлов.
  Codex один раз просит подтвердить новый хук: команда `/hooks` в Codex.
- **Одно окно настроек** — в окне виджетов вкладки: **Виджеты** (включить и выключить), **Остров**, **Погода**
  (найти свой город или село по названию, выбрать сайт погоды), **Темы** и **Моды**; шестерёнка — настройки:
  запуск, стекло, язык и свои **ключи API** (Spotify, Яндекс Погода, OpenWeatherMap).
  Выбор между вкладками перетекает каплей.
- **Нашёл баг?** Нажми кнопку с **жучком** вверху окна виджетов: откроется наш Telegram-канал
  [t.me/Liquid_Desktop](https://t.me/Liquid_Desktop) — напиши в комментариях, что случилось. Там же новости
  и обновления.
- **Мелочи** — **«Сообщить об ошибке»** в трее открывает готовый issue на GitHub (версия, Windows, последняя
  ошибка; имя пользователя и пути убираются); **игровой режим** ставит виджеты на паузу, пока игра или видео на весь
  экран; обновления ставятся в один клик из трея.

### Быстрый старт — Python не нужен

1. Открой [**Releases**](https://github.com/Hirtou/liquid-desktop/releases/latest) и скачай **`LiquidDesktop-setup.exe`** (~4 МБ).
2. Запусти его. Права администратора не нужны: ставится в папку пользователя, в «Пуске» появится **Liquid Desktop**.
   Если SmartScreen спросит — **Подробнее → Выполнить в любом случае** (установщик без цифровой подписи).
3. Сразу после установки сами запускаются окно виджетов и динамический остров — ничего нажимать не нужно.
   Галочки **«Запускать с Windows»** (виджеты и остров) включены по умолчанию.

**Обновления:** когда выйдет новая сборка, придёт уведомление Windows с номером версии, а вверху окна виджетов (и в меню
в трее) появится синяя кнопка **«Установить обновление»** — один клик, виджеты и настройки останутся. **Удалить:** Параметры Windows → Приложения → Liquid Desktop.

Без установщика: скачай **`LiquidDesktop-portable-win64.zip`**, распакуй куда удобно и дважды щёлкни
**`Start widgets.bat`** / **`Start Dynamic Island.bat`**. Удалить — выйти из обеих программ и стереть папку.

### Сборка из исходников

Windows 10 или 11 и [Rust](https://rustup.rs): `cd rust`, потом `cargo build --release`. Подробнее — [rust/README.md](rust/README.md).

Старая версия на Python по-прежнему запускается из исходников: открой `desktop-widgets` или `dynamic-island` и дважды щёлкни
`run.bat` (нужен [Python 3.12](https://www.python.org/downloads/)). Нового в ней больше не будет.

### Что где

| Что | Где |
|---|---|
| Включить/выключить виджеты, стекло, тема | Окно виджетов, вкладка **Виджеты** (значок в трее → **Открыть**) |
| Остров: вид, стекло, язык | Окно виджетов, вкладка **Остров** |
| Город или село и сайт погоды | Окно виджетов, вкладка **Погода** (поиск по названию) |
| Язык (English / Русский / Українська / Español) | Шестерёнка → **Программа** |
| Запуск вместе с Windows | Шестерёнка → **Запуск и работа** |
| Свои ключи API (Spotify, сайты погоды) | Шестерёнка → **Ключи API** |
| Настройки одного виджета (размер, вид, город…) | Правый клик по виджету |
| Спрятать / вернуть остров | **Ctrl+Alt+I** (сменить — `dynamic-island/config.json` → `"hotkey"`) |
| Выключить остров совсем (оставить только виджеты, например ради другого острова) | Вкладка **Остров** → **Динамический остров**: закрывается и больше не запускается с Windows |
| Claude Code / Codex / Antigravity на острове | Вкладка **Остров** → **AI-помощники** |
| Громкость | Колесо мыши над островом |
| Сердечко «в любимые» Spotify (по желанию) | Правый клик по плееру → войти (нужен свой бесплатный Client ID на developer.spotify.com — вписать в Шестерёнка → **Ключи API**) |
| Откуда погода | Правый клик по погоде → **Откуда погода**: Open-Meteo (по умолчанию, без ключа), MET Norway (yr.no, без ключа), Яндекс Погода или OpenWeatherMap (свой ключ). Сайт не ответил — погода берётся с другого |

Настройки сохраняются рядом с программой (`config.json` в каждой папке и `state.json`) и остаются на твоём компьютере.

### Ограничения (бета)

- Только Windows. Виджет «Видеокарта»: NVIDIA — напрямую из драйвера, AMD Radeon и Intel — средствами самой Windows
  (температура есть, когда её отдаёт драйвер; у встроенной графики её часто нет).
- Моды сообщества на Python в версии на Rust не работают; Желе, Блокбаст и Flappy Bird встроены.
- Проверено на Windows 11 и на чистой Windows 10 22H2. Если в 0.5.6 или новее видна жёлтая полоса у края экрана, напиши нам.
- Остров показывается только на главном мониторе.
- Остров прячется от захвата экрана, чтобы видеть, что под стеклом; на скриншотах он появляется
  сам при PrtSc / Win+Shift+S.

### Лицензия

[MIT](LICENSE) — можно свободно пользоваться, менять и делиться. Сообщения о багах и правки приветствуются.
Автор: [Hirtou](https://github.com/Hirtou). Делаешь копию или свою версию — оставь файл [LICENSE](LICENSE) со строкой об авторе.

<div align="center">

<img src="screenshots/widgets_dark_ru.png" width="49%"> <img src="screenshots/widgets_light_ru.png" width="49%">

<img src="screenshots/island_dark_ru.png" width="80%">

<img src="screenshots/settings_ru.png" width="100%" alt="Одно окно настроек: вкладки Виджеты, Остров и Погода">

<img src="screenshots/claude_ru.png" width="80%" alt="Виджет «Клод»: чем сейчас занят Claude Code">

</div>
