"""Sonidos de «Aleteo»: se sintetizan como .wav (sin dependencias) y se reproducen con QtMultimedia.

Si falta la carpeta sounds/ o algún archivo, se vuelve a generar al iniciar.
En Windows, si QtMultimedia no está disponible, se usa winsound.
"""
import math
import os
import random
import struct
import wave

RATE = 22050
NAMES = ("flap", "score", "star", "power", "saved", "crash", "stage", "warn", "record")


# ---------- síntesis ----------

def _shape(kind, phase):
    s = math.sin(phase)
    if kind == "tri":
        return 2 / math.pi * math.asin(s)
    if kind == "square":
        return 0.55 if s >= 0 else -0.55
    return s


def tone(f0, f1, dur, kind="sine", vol=0.5, attack=0.004, power=1.6):
    n = max(1, int(RATE * dur))
    out, phase = [], 0.0
    for i in range(n):
        t = i / n
        phase += 2 * math.pi * (f0 + (f1 - f0) * t) / RATE
        env = min(1.0, i / (RATE * attack + 1)) * (1 - t) ** power
        out.append(_shape(kind, phase) * env * vol)
    return out


def noise(dur, vol=0.5, smooth=0.25, seed=1, power=2.0):
    rng, n, y, out = random.Random(seed), max(1, int(RATE * dur)), 0.0, []
    for i in range(n):
        y += smooth * (rng.uniform(-1, 1) - y)
        out.append(y * vol * (1 - i / n) ** power)
    return out


def mix(*parts):
    """parts: (muestras, desfase en segundos)."""
    size = max(int(RATE * at) + len(s) for s, at in parts)
    out = [0.0] * size
    for samples, at in parts:
        start = int(RATE * at)
        for i, v in enumerate(samples):
            out[start + i] += v
    return out


def melody(notes, kind="sine", vol=0.45, gap=0.0):
    """notes: (frecuencia, duración)."""
    parts, at = [], 0.0
    for freq, dur in notes:
        parts.append((tone(freq, freq, dur, kind, vol, power=1.1), at))
        at += dur + gap
    return mix(*parts)


SOUNDS = {
    "flap": lambda: mix((tone(330, 640, 0.09, "tri", 0.45, power=1.2), 0),
                        (noise(0.05, 0.10, 0.5, 3), 0)),
    "score": lambda: melody([(988, 0.06), (1319, 0.11)], "sine", 0.4),
    "star": lambda: melody([(1047, 0.05), (1319, 0.05), (1568, 0.05), (2093, 0.12)], "tri", 0.38),
    "power": lambda: mix((tone(300, 1300, 0.28, "tri", 0.4, power=0.8), 0),
                         (tone(600, 2600, 0.28, "sine", 0.16, power=0.8), 0.02)),
    "saved": lambda: mix((tone(900, 260, 0.22, "square", 0.25, power=1.0), 0),
                         (noise(0.12, 0.25, 0.4, 5), 0), (tone(1568, 1568, 0.18, "sine", 0.3), 0.1)),
    "crash": lambda: mix((noise(0.38, 0.8, 0.18, 9, 1.5), 0), (tone(190, 50, 0.32, "tri", 0.7, power=1.0), 0)),
    "stage": lambda: melody([(523, 0.09), (659, 0.09), (784, 0.09), (1047, 0.3)], "tri", 0.42, 0.01),
    "warn": lambda: mix((tone(620, 620, 0.08, "square", 0.22, power=0.5), 0),
                        (tone(620, 620, 0.08, "square", 0.22, power=0.5), 0.14)),
    "record": lambda: melody([(784, 0.09), (988, 0.09), (1175, 0.09), (1568, 0.09), (1175, 0.07),
                              (1568, 0.3)], "tri", 0.42, 0.01),
}


def write_wav(path, samples):
    peak = max(1e-9, max(abs(v) for v in samples))
    scale = min(1.0, 0.92 / peak)
    with wave.open(path, "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, v * scale)) * 32767)) for v in samples))


def ensure(folder):
    """Crea los .wav que falten. Devuelve la carpeta usada (por si la original no se puede escribir)."""
    try:
        os.makedirs(folder, exist_ok=True)
        for name in NAMES:
            path = os.path.join(folder, name + ".wav")
            if not os.path.exists(path) or os.path.getsize(path) < 100:
                write_wav(path, SOUNDS[name]())
        return folder
    except OSError:
        import tempfile
        return ensure(os.path.join(tempfile.gettempdir(), "aleteo_sounds"))


# ---------- reproducción ----------

class Sfx:
    def __init__(self, folder, parent=None, enabled=True, volume=0.6):
        self.folder = ensure(folder)
        self.enabled, self.volume, self.fx = enabled, volume, {}
        try:
            from PySide6.QtCore import QUrl
            from PySide6.QtMultimedia import QSoundEffect
            for name in NAMES:
                effect = QSoundEffect(parent)
                effect.setSource(QUrl.fromLocalFile(os.path.join(self.folder, name + ".wav")))
                effect.setVolume(volume)
                self.fx[name] = effect
        except Exception:
            self.fx = {}

    def set_volume(self, volume):
        self.volume = max(0.0, min(1.0, volume))
        for effect in self.fx.values():
            effect.setVolume(self.volume)

    def path(self, name):
        return os.path.join(self.folder, name + ".wav")

    def play(self, name):
        if not self.enabled or name not in NAMES:
            return
        try:
            effect = self.fx.get(name)
            if effect is not None:
                effect.play()
                return
            import winsound
            winsound.PlaySound(self.path(name), winsound.SND_FILENAME | winsound.SND_ASYNC)
        except Exception:
            pass  # sin audio disponible: el juego sigue en silencio


if __name__ == "__main__":
    ensure(os.path.join(os.path.dirname(os.path.abspath(__file__)), "sounds"))
