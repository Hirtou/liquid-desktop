"""Textos de «Aleteo» en español, ruso, ucraniano e inglés."""

LANGS = (("es", "Español"), ("ru", "Русский"), ("uk", "Українська"), ("en", "English"))
CODES = tuple(code for code, _ in LANGS)

_SKINS = {
    "es": ("Sol", "Menta", "Cielo", "Noche", "Arcoíris", "Fuego", "Hielo", "Oro", "Neón", "Galaxia"),
    "ru": ("Солнце", "Мята", "Небо", "Ночь", "Радуга", "Огонь", "Лёд", "Золото", "Неон", "Галактика"),
    "uk": ("Сонце", "М'ята", "Небо", "Ніч", "Веселка", "Вогонь", "Лід", "Золото", "Неон", "Галактика"),
    "en": ("Sun", "Mint", "Sky", "Night", "Rainbow", "Fire", "Ice", "Gold", "Neon", "Galaxy"),
}
_SKIN_KEYS = ("sun", "mint", "sky", "night", "rainbow", "fire", "ice", "gold", "neon", "galaxy")

_STAGES = {
    "es": ("Pradera", "Cumbres ventosas", "Mundo de hielo", "Volcán", "Galaxia"),
    "ru": ("Луга", "Ветреные кручи", "Ледяной мир", "Вулкан", "Галактика"),
    "uk": ("Луки", "Вітряні кручі", "Крижаний світ", "Вулкан", "Галактика"),
    "en": ("Meadow", "Windy Peaks", "Ice World", "Volcano", "Galaxy"),
}
_STAGE_KEYS = ("meadow", "wind", "ice", "volcano", "galaxy")

STRINGS = {
    "es": {
        "m_pin": "Fijar", "m_unpin": "Soltar", 
        "title": "Flappy Bird", "tap": "Clic o Espacio para volar",
        "use_move": "Usa «Mover widgets» para jugar",
        "level_best": "{level} · récord {best}", "challenge": "Reto de hoy: {n} puntos",
        "challenge_done": "¡Reto de hoy cumplido!", "games_stars": "Partidas {g} · ★ {s}",
        "world_line": "Mundo {n}: {name}", "paused": "En pausa", "resume": "Clic o Espacio para seguir",
        "over": "Fin del vuelo", "points_best": "Puntos {s} · récord {b}", "stars_line": "Estrellas ★ {n}",
        "medal": "Medalla: {m}", "medal_hint": "Medalla Bronce a los 10 puntos",
        "new_record": "¡Nuevo récord!", "challenge_won": "¡Reto cumplido! +{n} ★",
        "unlocked": "¡Desbloqueaste: {names}!", "world_unlocked": "¡Mundo nuevo: {name}!",
        "again": "Clic para jugar otra vez", "best_hdr": "Récord {n}", "slow_short": "Lento", "x2": "x2",
        "banner": "¡Mundo {n}: {name}!", "saved": "¡Salvado!",
        "shield": "Escudo", "slow": "Cámara lenta", "double": "Puntos x2",
        "m_continue": "Continuar", "m_pause": "Pausar", "m_new": "Nueva partida",
        "m_level": "Dificultad", "easy": "Fácil", "normal": "Normal", "hard": "Difícil",
        "m_bird": "Pajarito", "need": "{name} (faltan {n} ★)", "m_world": "Mundo inicial",
        "locked": "{name} (bloqueado)", "m_reset": "Borrar progreso",
        "m_reset_yes": "Sí, borrar récords y estrellas", "m_sound": "Sonido", "m_sound_off": "Sin sonido", "m_lang": "Idioma",
        "auto": "Automático", "square": "Cuadrado", "tall": "Vertical", "wide": "Paisaje",
        "platinum": "Platino", "gold": "Oro", "silver": "Plata", "bronze": "Bronce",
    },
    "ru": {
        "m_pin": "Закрепить", "m_unpin": "Открепить", 
        "title": "Flappy Bird", "tap": "Клик или пробел — лететь",
        "use_move": "Включи «Перемещение виджетов», чтобы играть",
        "level_best": "{level} · рекорд {best}", "challenge": "Задание дня: {n} очк.",
        "challenge_done": "Задание дня выполнено!", "games_stars": "Игр {g} · ★ {s}",
        "world_line": "Мир {n}: {name}", "paused": "Пауза", "resume": "Клик или пробел — продолжить",
        "over": "Конец полёта", "points_best": "Очки {s} · рекорд {b}", "stars_line": "Звёзды ★ {n}",
        "medal": "Медаль: {m}", "medal_hint": "Бронзовая медаль за 10 очков",
        "new_record": "Новый рекорд!", "challenge_won": "Задание выполнено! +{n} ★",
        "unlocked": "Открыто: {names}!", "world_unlocked": "Новый мир: {name}!",
        "again": "Клик — играть снова", "best_hdr": "Рекорд {n}", "slow_short": "Замедл.", "x2": "x2",
        "banner": "Мир {n}: {name}!", "saved": "Спасён!",
        "shield": "Щит", "slow": "Замедление", "double": "Очки x2",
        "m_continue": "Продолжить", "m_pause": "Пауза", "m_new": "Новая игра",
        "m_level": "Сложность", "easy": "Лёгкая", "normal": "Обычная", "hard": "Сложная",
        "m_bird": "Птичка", "need": "{name} (нужно ещё {n} ★)", "m_world": "Начальный мир",
        "locked": "{name} (закрыт)", "m_reset": "Стереть прогресс",
        "m_reset_yes": "Да, стереть рекорды и звёзды", "m_sound": "Звук", "m_sound_off": "Без звука", "m_lang": "Язык",
        "auto": "Авто", "square": "Квадрат", "tall": "Вертикальный", "wide": "Альбомный",
        "platinum": "Платина", "gold": "Золото", "silver": "Серебро", "bronze": "Бронза",
    },
    "uk": {
        "m_pin": "Закріпити", "m_unpin": "Відкріпити", 
        "title": "Flappy Bird", "tap": "Клік або пробіл — летіти",
        "use_move": "Увімкни «Переміщення віджетів», щоб грати",
        "level_best": "{level} · рекорд {best}", "challenge": "Завдання дня: {n} очок",
        "challenge_done": "Завдання дня виконано!", "games_stars": "Ігор {g} · ★ {s}",
        "world_line": "Світ {n}: {name}", "paused": "Пауза", "resume": "Клік або пробіл — продовжити",
        "over": "Кінець польоту", "points_best": "Очки {s} · рекорд {b}", "stars_line": "Зірки ★ {n}",
        "medal": "Медаль: {m}", "medal_hint": "Бронзова медаль за 10 очок",
        "new_record": "Новий рекорд!", "challenge_won": "Завдання виконано! +{n} ★",
        "unlocked": "Відкрито: {names}!", "world_unlocked": "Новий світ: {name}!",
        "again": "Клік — грати знову", "best_hdr": "Рекорд {n}", "slow_short": "Повільно", "x2": "x2",
        "banner": "Світ {n}: {name}!", "saved": "Врятовано!",
        "shield": "Щит", "slow": "Уповільнення", "double": "Очки x2",
        "m_continue": "Продовжити", "m_pause": "Пауза", "m_new": "Нова гра",
        "m_level": "Складність", "easy": "Легка", "normal": "Звичайна", "hard": "Складна",
        "m_bird": "Пташка", "need": "{name} (бракує {n} ★)", "m_world": "Початковий світ",
        "locked": "{name} (закрито)", "m_reset": "Стерти прогрес",
        "m_reset_yes": "Так, стерти рекорди й зірки", "m_sound": "Звук", "m_sound_off": "Без звуку", "m_lang": "Мова",
        "auto": "Авто", "square": "Квадрат", "tall": "Вертикальний", "wide": "Альбомний",
        "platinum": "Платина", "gold": "Золото", "silver": "Срібло", "bronze": "Бронза",
    },
    "en": {
        "m_pin": "Pin", "m_unpin": "Unpin", 
        "title": "Aleteo", "tap": "Click or Space to fly",
        "use_move": "Use “Move widgets” to play",
        "level_best": "{level} · best {best}", "challenge": "Today's challenge: {n} points",
        "challenge_done": "Today's challenge done!", "games_stars": "Games {g} · ★ {s}",
        "world_line": "World {n}: {name}", "paused": "Paused", "resume": "Click or Space to resume",
        "over": "Flight over", "points_best": "Score {s} · best {b}", "stars_line": "Stars ★ {n}",
        "medal": "Medal: {m}", "medal_hint": "Bronze medal at 10 points",
        "new_record": "New record!", "challenge_won": "Challenge done! +{n} ★",
        "unlocked": "Unlocked: {names}!", "world_unlocked": "New world: {name}!",
        "again": "Click to play again", "best_hdr": "Best {n}", "slow_short": "Slow", "x2": "x2",
        "banner": "World {n}: {name}!", "saved": "Saved!",
        "shield": "Shield", "slow": "Slow motion", "double": "Double points",
        "m_continue": "Resume", "m_pause": "Pause", "m_new": "New game",
        "m_level": "Difficulty", "easy": "Easy", "normal": "Normal", "hard": "Hard",
        "m_bird": "Bird", "need": "{name} ({n} ★ to go)", "m_world": "Starting world",
        "locked": "{name} (locked)", "m_reset": "Erase progress",
        "m_reset_yes": "Yes, erase records and stars", "m_sound": "Sound", "m_sound_off": "Muted", "m_lang": "Language",
        "auto": "Automatic", "square": "Square", "tall": "Tall", "wide": "Wide",
        "platinum": "Platinum", "gold": "Gold", "silver": "Silver", "bronze": "Bronze",
    },
}

for _code in CODES:
    STRINGS[_code].update({"skin_" + k: v for k, v in zip(_SKIN_KEYS, _SKINS[_code])})
    STRINGS[_code].update({"stage_" + k: v for k, v in zip(_STAGE_KEYS, _STAGES[_code])})


def normalize(code, default="en"):
    """'es-PE', 'ru_RU', 'UK' → 'es', 'ru', 'uk'. Lo desconocido cae en `default`."""
    short = str(code or "").replace("_", "-").split("-")[0].strip().lower()
    return short if short in CODES else default


def tr(lang, key, **kw):
    text = STRINGS.get(lang, STRINGS["es"]).get(key) or STRINGS["es"].get(key) or key
    try:
        return text.format(**kw) if kw else text
    except (KeyError, IndexError):
        return text
