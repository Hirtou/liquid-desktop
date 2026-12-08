"""Reglas de «Aleteo» v2 (sin Qt): física, mundos, obstáculos, estrellas, poderes y puntaje.

Cada 10 columnas superadas se pasa al mundo siguiente (5 mundos, luego vuelve a empezar más rápido):
  meadow  - columnas fijas
  wind    - columnas con el hueco que sube y baja
  ice     - columnas + cuchillas giratorias entre ellas
  volcano - columnas + bolas de fuego que avisan y salen disparadas
  galaxy  - hueco móvil + minas pulsantes + cometas (todo junto)
"""
import math
import random

HEIGHT = 352          # alto del mundo; el ancho depende de la forma del widget
HEADER = 38           # franja superior: marcador (y por ahí se arrastra el widget)
FLOOR = HEIGHT - 22
RADIUS = 11           # colisión del pájaro (un poco menor que el dibujo)
GRAVITY, FLAP, MAX_FALL = 880.0, -265.0, 380.0
PILLAR = 46
STAGE_LEN = 10        # columnas por mundo

STAGES = ("meadow", "wind", "ice", "volcano", "galaxy")
RULES = {   # amp: vaivén del hueco, freq: su rapidez, gap: ajuste del hueco,
            # hazard: obstáculo entre columnas, fire: un cometa cada N columnas
    "meadow": {"amp": 0, "freq": 0.0, "gap": 0, "hazard": None, "fire": 0},
    "wind": {"amp": 24, "freq": 1.3, "gap": -4, "hazard": None, "fire": 0},
    "ice": {"amp": 0, "freq": 0.0, "gap": -2, "hazard": "blade", "fire": 0},
    "volcano": {"amp": 0, "freq": 0.0, "gap": -6, "hazard": None, "fire": 2},
    "galaxy": {"amp": 28, "freq": 1.8, "gap": -10, "hazard": "orb", "fire": 3},
}

LEVELS = {  # velocidad, hueco, distancia entre columnas
    "easy": {"speed": 95.0, "gap": 132, "space": 205},
    "normal": {"speed": 118.0, "gap": 114, "space": 190},
    "hard": {"speed": 145.0, "gap": 100, "space": 182},
}
MEDALS = ((50, "platinum"), (35, "gold"), (20, "silver"), (10, "bronze"))
POWERS = ("shield", "slow", "double")
SLOW_TIME, DOUBLE_TIME, SAFE_TIME = 5.0, 8.0, 1.3
FIRE_WARN = 1.15      # segundos de aviso antes de que salga un cometa
FIRE_SPEED = 110.0    # velocidad extra del cometa


def medal(score):
    return next((name for points, name in MEDALS if score >= points), None)


def stage_name(index):
    return STAGES[index % len(STAGES)]


class Game:
    def __init__(self, width=352, level="normal", seed=None, start_stage=0):
        self.rng = random.Random(seed)
        self.width = width
        self.level = level if level in LEVELS else "normal"
        self.start_stage = max(0, min(len(STAGES) - 1, int(start_stage or 0)))
        self.reset()

    def reset(self):
        self.state = "ready"            # ready, play, pause, over
        self.x = max(56.0, self.width * 0.26)
        self.y, self.vy = HEIGHT * 0.48, 0.0
        self.score = self.stars = self.passed = 0
        self.shield = False
        self.slow = self.double = self.safe = 0.0
        self.pillars, self.items, self.hazards = [], [], []
        self.events = []                # (tipo, x, y, texto); texto "@clave[:arg]" se traduce en el widget
        self.time = self.scroll = 0.0
        self.last_gap = HEIGHT * 0.48
        self.spawned = 0                # columnas creadas (decide el mundo de cada una)
        self.stage = self.start_stage

    # ---------- mundos ----------

    def stage_of(self, n):
        """Índice de mundo (0-4) de la columna número n (empezando en 0)."""
        return (self.start_stage + n // STAGE_LEN) % len(STAGES)

    def stage_key(self):
        return STAGES[self.stage]

    def lap(self):
        """Vueltas completas por los 5 mundos (cada vuelta es un poco más rápida)."""
        return (self.start_stage * STAGE_LEN + self.passed) // (STAGE_LEN * len(STAGES))

    # ---------- control ----------

    def flap(self):
        if self.state == "ready":
            self.state = "play"
        if self.state == "play":
            self.vy = FLAP
            self.events.append(("flap", self.x, self.y, ""))
        elif self.state == "pause":
            self.state = "play"

    def pause(self):
        if self.state == "play":
            self.state = "pause"

    def speed(self):
        base = LEVELS[self.level]["speed"] + min(self.passed, 30) * 1.2 + min(self.lap(), 3) * 8
        return base * (0.62 if self.slow > 0 else 1.0)

    def gap(self, stage=None):
        rule = RULES[STAGES[self.stage if stage is None else stage]]
        return max(72.0, LEVELS[self.level]["gap"] - min(self.passed, 24) * 0.5 + rule["gap"])

    # ---------- creación de obstáculos ----------

    def _spawn(self, x):
        n = self.spawned
        self.spawned += 1
        idx = self.stage_of(n)
        rule = RULES[STAGES[idx]]
        gap = self.gap(idx)
        low, high = HEADER + 18 + gap / 2, FLOOR - 18 - gap / 2
        reach = 70 if rule["amp"] else 85       # con hueco móvil, saltos menores entre columnas
        previous = self.last_gap
        center = self.rng.uniform(max(low, previous - reach), min(high, previous + reach))
        self.last_gap = center
        amp = max(0.0, min(rule["amp"], center - low, high - center))
        pillar = {"x": x, "cy": center, "amp": amp, "freq": rule["freq"], "gap": gap,
                  "phase": self.rng.uniform(0, math.tau), "stage": STAGES[idx], "done": False,
                  "top": center - gap / 2, "bottom": center + gap / 2}
        self.pillars.append(pillar)
        if n > 0:
            self._spawn_hazard(rule, x, previous, center)
        roll = self.rng.random()
        if roll < 0.10:
            kind = self.rng.choice(POWERS)
        elif roll < 0.65:
            kind = "star"
        else:
            return
        self.items.append({"x": x + PILLAR / 2, "y": center + self.rng.uniform(-18, 18), "kind": kind})

    def _spawn_hazard(self, rule, x, previous, center):
        """Obstáculo entre dos columnas, siempre lejos de la línea que une los dos huecos."""
        kind = rule["hazard"]
        if kind and self.rng.random() < 0.75:
            mid = (previous + center) / 2
            options = [y for y in (mid - self.rng.uniform(80, 105), mid + self.rng.uniform(80, 105))
                       if HEADER + 26 <= y <= FLOOR - 26]
            if options:
                radius = 13 if kind == "blade" else 12
                self.hazards.append({"kind": kind, "x": x - LEVELS[self.level]["space"] / 2 + PILLAR / 2,
                                     "y": self.rng.choice(options), "r": radius, "warn": 0.0})
        every = rule["fire"]
        if every and self.spawned % every == 0 and self.state == "play":
            self.hazards.append({"kind": "fire", "x": self.width - 16, "y": self.y, "r": 9,
                                 "warn": FIRE_WARN})
            self.events.append(("warn", self.width - 16, self.y, ""))

    # ---------- avance ----------

    def step(self, dt):
        """Avanza dt segundos en pasos pequeños (para no atravesar columnas)."""
        while dt > 1e-9 and self.state == "play":
            part = min(dt, 1 / 120)
            self._advance(part)
            dt -= part

    def _advance(self, dt):
        self.time += dt
        for name in ("slow", "double", "safe"):
            setattr(self, name, max(0.0, getattr(self, name) - dt))
        slow = 0.75 if self.slow > 0 else 1.0
        self.vy = min(MAX_FALL, self.vy + GRAVITY * dt * slow)
        self.y += self.vy * dt * slow
        move = self.speed() * dt
        self.scroll += move
        for thing in self.pillars + self.items:
            thing["x"] -= move
        for h in self.hazards:
            if h["kind"] == "fire":
                if h["warn"] > 0:               # avisa en el borde y apunta al pájaro
                    h["warn"] -= dt
                    if h["warn"] > 0.3:
                        h["y"] += (min(FLOOR - 14, max(HEADER + 14, self.y)) - h["y"]) * min(1.0, dt * 8)
                else:
                    h["x"] -= move + FIRE_SPEED * dt * (0.62 if self.slow > 0 else 1.0)
            else:
                h["x"] -= move
        space = LEVELS[self.level]["space"]
        if not self.pillars:
            self._spawn(self.width + 30)
        while self.pillars[-1]["x"] + space < self.width + PILLAR:
            self._spawn(self.pillars[-1]["x"] + space)
        self.pillars = [p for p in self.pillars if p["x"] > -PILLAR - 5]
        for p in self.pillars:
            if p["amp"]:
                off = p["amp"] * math.sin(p["freq"] * self.time + p["phase"])
                p["top"], p["bottom"] = p["cy"] - p["gap"] / 2 + off, p["cy"] + p["gap"] / 2 + off
        self.hazards = [h for h in self.hazards if h["x"] > -30]

        for p in self.pillars:
            if not p["done"] and p["x"] + PILLAR < self.x - RADIUS:
                p["done"] = True
                self.passed += 1
                points = 2 if self.double > 0 else 1
                self.score += points
                self.events.append(("score", self.x, self.y, f"+{points}"))
                now = self.stage_of_passed()
                if now != self.stage:
                    self.stage = now
                    self.events.append(("stage", self.width / 2, HEADER + 40, f"@stage:{now}"))

        for item in list(self.items):
            if (item["x"] - self.x) ** 2 + (item["y"] - self.y) ** 2 < (RADIUS + 10) ** 2:
                self.items.remove(item)
                self._take(item["kind"])
            elif item["x"] < -20:
                self.items.remove(item)

        for h in list(self.hazards):
            if h["kind"] == "fire" and h["warn"] > 0:
                continue
            if (h["x"] - self.x) ** 2 + (h["y"] - self.y) ** 2 < (h["r"] + RADIUS - 3) ** 2:
                if self._hit() and h["kind"] == "fire":
                    self.hazards.remove(h)
                if self.state == "over":
                    return

        if self.y < HEADER + RADIUS:
            self.y, self.vy = HEADER + RADIUS, 0.0
        if self.y > FLOOR - RADIUS:
            self.y = FLOOR - RADIUS
            if self._hit():
                self.vy = FLAP
        elif any(self._touches(p) for p in self.pillars):
            self._hit()

    def stage_of_passed(self):
        return self.stage_of(self.passed)

    def _touches(self, p):
        nx = min(max(self.x, p["x"]), p["x"] + PILLAR)
        if (self.x - nx) ** 2 >= RADIUS ** 2:
            return False
        reach = (RADIUS ** 2 - (self.x - nx) ** 2) ** 0.5
        return self.y - reach < p["top"] or self.y + reach > p["bottom"]

    def _hit(self):
        """Choque. True si el pájaro sobrevive (escudo o protección temporal)."""
        if self.state == "over":
            return False
        if self.safe > 0:
            return True
        if self.shield:
            self.shield, self.safe = False, SAFE_TIME
            self.events.append(("saved", self.x, self.y, "@saved"))
            return True
        self.state = "over"
        self.events.append(("crash", self.x, self.y, ""))
        return False

    def _take(self, kind):
        if kind == "star":
            self.stars += 1
            self.events.append(("star", self.x, self.y, "★ +1"))
            return
        if kind == "shield":
            self.shield = True
        elif kind == "slow":
            self.slow = SLOW_TIME
        else:
            self.double = DOUBLE_TIME
        self.events.append(("power", self.x, self.y, f"@{kind}"))


# ---------- progreso guardado ----------

SKINS = (("sun", 0), ("mint", 15), ("sky", 40), ("night", 80), ("rainbow", 150),
         ("fire", 230), ("ice", 330), ("gold", 450), ("neon", 600), ("galaxy", 800))
CHALLENGE_PRIZE = 10


def challenge(day):
    """Reto del día (day = date.toordinal()): llegar a N puntos."""
    return 8 + (day * 7) % 13


def worlds_unlocked(save):
    """Cuántos mundos se pueden elegir como mundo inicial (1 a 5)."""
    return max(1, min(len(STAGES), int(save.get("worlds", 1))))


def finish(save, game, day):
    """Suma una partida terminada al progreso (un dict).
    -> {record, challenge, unlocked (claves de skin), world (clave del mundo nuevo o None)}."""
    best = save.setdefault("best", {})
    record = game.score > best.get(game.level, 0)
    if record:
        best[game.level] = game.score
    before = save.get("total_stars", 0)
    won = game.score >= challenge(day) and save.get("challenge_day") != day
    earned = game.stars + (CHALLENGE_PRIZE if won else 0)
    if won:
        save["challenge_day"] = day
    save["total_stars"] = before + earned
    save["games"] = save.get("games", 0) + 1
    save["points"] = save.get("points", 0) + game.score
    unlocked = [key for key, need in SKINS if before < need <= before + earned]
    reached = min(len(STAGES) - 1, game.start_stage + game.passed // STAGE_LEN) + 1
    old_worlds = worlds_unlocked(save)
    world = None
    if reached > old_worlds:
        save["worlds"] = reached
        world = STAGES[reached - 1]
    return {"record": record, "challenge": won, "unlocked": unlocked, "world": world}
