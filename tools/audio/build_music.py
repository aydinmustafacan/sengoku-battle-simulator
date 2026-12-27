"""Composes the battle music into assets/audio/music.

    python tools/audio/build_music.py

Original music in the miyako-bushi scale on D, for taiko (the recorded strike),
horagai (the recorded call), shakuhachi, shamisen, woodblocks and low strings.

The battle loops (approach, skirmish, melee, losing, routing) share one tempo
and length, so the game can fade from one to another in step.
"""

from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import lfilter, resample_poly

import dsp

SR = 32000
AUDIO = Path(__file__).resolve().parents[2] / "assets/audio"
rng = np.random.default_rng(1615)

BEAT = 0.625  # 96 beats a minute
BAR = 4 * BEAT
BARS = 12
SCALE = [0, 1, 5, 7, 8]  # D Eb G A Bb


def note(degree):
    """Frequency of a scale degree; 0 is D4, 5 is D5, -5 is D3."""
    octave, step = divmod(degree, 5)
    return 293.66 * 2 ** (octave + SCALE[step] / 12)


def recording(name):
    x, sr = sf.read(AUDIO / f"{name}.wav")
    x = resample_poly(x, SR, sr, axis=0)
    return x / np.abs(x).max()


TAIKO = recording("signals/taiko_01")
HORAGAI = recording("signals/horagai_01")


def horagai_pitch():
    mid = HORAGAI[SR : 3 * SR].mean(axis=1)
    spectrum = np.abs(np.fft.rfft(mid * np.hanning(len(mid))))
    freqs = np.fft.rfftfreq(len(mid), 1 / SR)
    low = (freqs > 80) & (freqs < 900)
    return freqs[low][spectrum[low].argmax()]


HORN_HZ = horagai_pitch()


def taiko(size=1.0, hard=1.0):
    """The big drum; a smaller size is higher and shorter. Soft strokes are duller."""
    x = dsp.pitch(TAIKO, 1 / size)
    return x if hard >= 1 else dsp.filt(x, "low", 500 + 3500 * hard, SR) * hard


def shime():
    n = int(0.16 * SR)
    t = np.arange(n) / SR
    tone = np.sin(2 * np.pi * 410 * t) + 0.6 * np.sin(2 * np.pi * 655 * t) + 0.4 * np.sin(2 * np.pi * 930 * t)
    return 0.4 * tone * np.exp(-t * 38) + 0.5 * dsp.filt(rng.standard_normal(n), "high", 1500, SR) * np.exp(-t * 70)


def wood(f=1150):
    n = int(0.12 * SR)
    t = np.arange(n) / SR
    return (np.sin(2 * np.pi * f * t) + 0.5 * np.sin(2 * np.pi * f * 2.71 * t)) * np.exp(-t * 60)


def flute(f, seconds, scoop=0.06):
    """Shakuhachi: a breathy near-sine that slides up into the note and shakes more as it goes on."""
    n = int(seconds * SR)
    t = np.arange(n) / SR
    bend = 1 - scoop * np.exp(-t * 14)
    shake = 1 + 0.011 * np.clip((t - 0.35) * 1.5, 0, 1) * np.sin(2 * np.pi * 4.8 * t)
    p = 2 * np.pi * np.cumsum(f * bend * shake) / SR
    tone = np.sin(p) + 0.28 * np.sin(2 * p) + 0.16 * np.sin(3 * p) + 0.04 * np.sin(4 * p)
    breath = dsp.filt(rng.standard_normal(n), "band", (f * 0.9, min(f * 3.2, SR * 0.45)), SR, 1)
    attack = 1 + 1.5 * np.exp(-t * 18)
    env = np.minimum(t / 0.07, 1) * np.minimum((seconds - t) / min(0.35, seconds / 2), 1)
    return (tone + 0.22 * breath * attack) * env * (0.85 + 0.15 * np.sin(np.pi * t / seconds))


def shamisen(f, seconds=0.9, hard=1.0):
    """Karplus-Strong string with the bachi's slap on the skin."""
    n = int(seconds * SR)
    period = int(round(SR / f))
    pluck = np.zeros(n)
    pluck[:period] = rng.uniform(-1, 1, period)
    a = np.zeros(period + 2)
    a[0], a[period], a[period + 1] = 1, -0.496, -0.496
    x = lfilter([1], a, pluck)
    x = x + 0.5 * np.tanh(4 * x)  # sawari, the buzz
    slap = dsp.filt(rng.standard_normal(n), "band", (300, 1800), SR) * np.exp(-np.arange(n) / SR * 70)
    return dsp.fade((x * 0.6 + slap * 0.7) * hard, SR, 0.001, 0.05)


def strings(freqs, seconds, attack=0.8, bright=700):
    """Low strings: many detuned saws, slowly swelling."""
    n = int(seconds * SR)
    t = np.arange(n) / SR
    out = np.zeros((n, 2))
    for f in freqs:
        for k in range(6):
            d = 1 + rng.uniform(-0.004, 0.004)
            vib = 0.003 * np.sin(2 * np.pi * rng.uniform(4.5, 5.6) * t + rng.uniform(0, 6))
            p = np.cumsum(f * d * (1 + vib)) / SR + rng.random()
            out += dsp.stereo(2 * (p % 1) - 1, (k - 2.5) / 3.5)
    env = np.minimum(t / attack, 1) * np.minimum((seconds - t) / min(attack, seconds / 2), 1)
    return dsp.filt(out, "low", bright, SR) * env[:, None] / (6 * len(freqs)) * 2


def horn(f, seconds=4.0):
    ratio = f / HORN_HZ
    while ratio > 1.5:
        ratio /= 2
    while ratio < 0.67:
        ratio *= 2
    x = dsp.pitch(HORAGAI, ratio)[: int(seconds * SR)]
    return dsp.fade(x, SR, 0.02, 0.5)


class Piece:
    def __init__(self, bars, beat=BEAT):
        self.beat, self.bars = beat, bars
        self.buf = np.zeros((int(round(bars * 4 * beat * SR)), 2))

    def put(self, sound, bar, beat=0.0, gain=1.0, pan=0.0, human=0.006):
        """Bars and beats count from 0. Tails past the end come back at the start."""
        if sound.ndim == 1:
            sound = dsp.stereo(sound, pan)
        at = (bar * 4 + beat) * self.beat + abs(rng.normal(0, human))
        dsp.add(self.buf, sound, at * SR, gain, wrap=True)

    def beats(self, pattern, bars, make, gain=1.0, pan=0.0):
        """A bar of 16 steps: X strong, x middling, . a ghost stroke, - silent."""
        loud = {"X": 1.0, "x": 0.6, ".": 0.28}
        for bar in bars:
            for i, c in enumerate(pattern):
                if c in loud:
                    self.put(make(), bar, i / 4, gain * loud[c] * rng.uniform(0.9, 1.05), pan)

    def melody(self, notes, bar, play, gain, pan=0.0):
        """(beat from `bar`, degree, length in beats)"""
        for beat, degree, length in notes:
            self.put(play(note(degree), length * self.beat), bar, beat, gain, pan, human=0.012)

    def finish(self, name, rms_db, room=2.2, wet=0.35):
        x = dsp.reverb(self.buf, SR, rng, room, wet, 3500, wrap=True)
        x = dsp.level(dsp.loop_filt(x, "high", 32, SR), rms_db, peak=0.8).astype(np.float32)
        path = AUDIO / f"music/{name}.ogg"
        path.parent.mkdir(exist_ok=True)
        with sf.SoundFile(path, "w", SR, 2, format="OGG", subtype="VORBIS", compression_level=0.5) as f:
            for i in range(0, len(x), 8192):
                f.write(x[i : i + 8192])
        print(f"{name}: {len(x) / SR:.2f} s, {path.stat().st_size // 1024} KB")


def drone(piece, chords, gain, **how):
    """One chord of low strings after another, evenly over the piece, overlapping a little."""
    bars = piece.bars / len(chords)
    for i, chord in enumerate(chords):
        piece.put(strings([note(d) for d in chord], bars * 4 * piece.beat + 1.2, **how), i * bars, 0, gain)


def pluck(f, _seconds):
    return shamisen(f)


BREATH = [(0, 2, 3), (3, 3, 1), (4, 5, 4.5), (10, 4, 1), (11, 3, 1), (12, 2, 3.5)]
ANSWER = [(0, 3, 2), (2, 2, 1), (3, 1, 1), (4, 0, 5), (10, 1, 1.5), (11.5, 0, 4)]
LAMENT = [(0, 5, 3.5), (4, 4, 1), (5, 3, 3), (9, 1, 1.5), (10.5, 0, 5)]


def menu():
    p = Piece(12, beat=0.85)
    drone(p, [(-10, -7), (-9, -6), (-10, -7), (-8, -5)], 0.5, attack=2.0, bright=500)
    p.melody(BREATH, 0, flute, 0.30, -0.15)
    p.melody(ANSWER, 4, flute, 0.28, -0.15)
    p.melody(LAMENT, 8, flute, 0.26, -0.15)
    for bar, beat, d in [(3, 2, 0), (3, 3, 2), (7, 2, 3), (7, 2.5, 2), (7, 3, 0), (11, 2, -2), (11, 3, 0)]:
        p.put(shamisen(note(d), 1.4, 0.6), bar, beat, 0.22, 0.4)
    p.finish("menu_loop_01", -23, room=3.2, wet=0.55)


def deployment():
    p = Piece(12, beat=0.75)
    drone(p, [(-10,), (-10, -7), (-10,), (-9, -7)], 0.35, attack=2.0, bright=350)
    for bar in range(0, 12, 2):
        p.put(taiko(1.25, 0.55), bar, 0, 0.55)
        p.put(taiko(1.25, 0.35), bar, 2.5, 0.4)
    for bar in range(1, 12, 4):  # the woodblock that quickens, as before a play begins
        for i in range(9):
            p.put(wood(), bar, 4 * (1 - 0.72**i), 0.10 + 0.012 * i, 0.5)
    p.melody([(0, 0, 4), (5, 2, 2.5)], 4, flute, 0.16, -0.3)
    p.melody([(0, 3, 4), (5, 0, 3)], 10, flute, 0.16, -0.3)
    p.finish("deployment_loop_01", -25, room=2.8, wet=0.45)


def approach():
    p = Piece(BARS)
    drone(p, [(-10, -7), (-10, -7), (-9, -7), (-10, -7)], 0.5, attack=1.0, bright=450)
    p.beats("X---------x-----", range(BARS), lambda: taiko(1.2, 0.8), 0.8)
    p.beats("------.-------.-", range(BARS), lambda: taiko(0.7, 0.6), 0.4, 0.4)
    p.beats("----.-------x---", range(2, BARS), wood, 0.12, -0.5)
    p.beats("------------xxxX", [3, 7, 11], lambda: taiko(0.8, 0.7), 0.5, 0.2)
    p.put(horn(note(-5)), 4, 0, 0.12, -0.4)
    p.melody([(0, 0, 3), (3, 1, 3)], 8, flute, 0.12, 0.3)
    p.finish("approach_loop_01", -23)


def skirmish():
    p = Piece(BARS)
    drone(p, [(-10, -7), (-9, -6), (-10, -7), (-7, -5)], 0.5, attack=0.8, bright=600)
    p.beats("X-----x-X---x---", range(BARS), lambda: taiko(1.1, 0.9), 0.75)
    p.beats("x-.-x-.-x-.-x-..", range(BARS), shime, 0.16, 0.35)
    p.beats("----X-------X---", range(BARS), wood, 0.12, -0.5)
    p.beats("--------x-x-xxxx", [3, 7, 11], lambda: taiko(0.65, 0.9), 0.5, -0.3)
    riff = [(0, 0, 0.5), (0.75, 0, 0.5), (1.5, 1, 0.5), (2, 0, 1), (3, -2, 0.5), (3.5, -1, 0.5)]
    lift = [(0, 2, 0.5), (0.75, 2, 0.5), (1.5, 3, 0.5), (2, 2, 1), (3, 1, 0.5), (3.5, 0, 0.5)]
    for bar in range(BARS):
        p.melody(lift if bar % 4 == 2 else riff, bar, pluck, 0.20, -0.2)
    p.finish("skirmish_loop_01", -21)


def melee():
    p = Piece(BARS)
    drone(p, [(-10, -7), (-10, -7), (-9, -6), (-10, -7), (-8, -6), (-7, -5)], 0.6, attack=0.25, bright=900)
    p.beats("X--x--X-X--x-xX-", range(BARS), lambda: taiko(1.15), 0.8)
    p.beats("x-xxx-xxx-xxxxxx", range(BARS), shime, 0.18, 0.4)
    p.beats("--X---X---X--XX-", range(BARS), lambda: taiko(0.62), 0.42, -0.45)
    p.beats("X-X-X-X-XXXXXXXX", [5, 11], lambda: taiko(0.8), 0.6, 0.2)
    p.beats("X-------X-------", range(BARS), lambda: wood(820), 0.16, -0.6)
    for bar in range(0, BARS, 2):
        p.melody([(0, 0, 1), (0.5, 0, 1), (1, 1, 1), (1.5, 0, 1), (2, 3, 1), (2.5, 2, 1), (3, 1, 1), (3.5, 0, 1)], bar, pluck, 0.20, 0.15)
        p.melody([(0, -2, 1), (1, 0, 1), (1.5, 0, 1), (2.5, 1, 1), (3, -2, 1)], bar + 1, pluck, 0.20, 0.15)
    p.put(horn(note(-5)), 0, 0, 0.14, -0.3)
    p.put(horn(note(-2)), 6, 0, 0.14, 0.3)
    p.finish("melee_loop_01", -20, room=1.6, wet=0.28)


def losing():
    p = Piece(BARS)
    drone(p, [(-10, -9), (-10, -7), (-12, -9), (-10, -9)], 0.75, attack=0.7, bright=650)
    p.beats("X-x-----X-x-----", range(BARS), lambda: taiko(1.35), 0.8)  # a heartbeat
    p.beats("x..x..x..x..x.x.", range(BARS), lambda: taiko(0.7, 0.5), 0.3, 0.4)
    p.beats("X-X-X-X-X-X-X-X-", [3, 7, 11], shime, 0.15, -0.3)
    p.melody(LAMENT, 0, flute, 0.24, -0.2)
    p.melody([(0, 6, 2), (2, 5, 2), (4, 4, 1.5), (6, 3, 5), (12, 1, 3.5)], 6, flute, 0.24, -0.2)
    p.finish("losing_loop_01", -21.5)


def routing():
    p = Piece(BARS)
    # On G, whose fifth and octave sound open and sure.
    drone(p, [(-8, -5), (-8, -5), (-10, -7), (-8, -5)], 0.6, attack=0.4, bright=900)
    p.beats("X---X-x-X---X-xx", range(BARS), lambda: taiko(1.05), 0.75)
    p.beats("X-xxX-xxX-xxX-xx", range(BARS), shime, 0.18, 0.35)
    p.beats("----X-------X---", range(BARS), wood, 0.14, -0.5)
    tune = [(0, 2, 1.5), (1.5, 3, 0.5), (2, 5, 2), (4, 7, 1.5), (5.5, 5, 0.5), (6, 3, 2)]
    for bar in (0, 4, 8):
        p.melody(tune, bar, flute, 0.24, -0.2)
        p.melody([(b, d, 1) for b, d, _ in tune], bar + 2, pluck, 0.22, 0.25)
    p.put(horn(note(-3)), 2, 0, 0.16, -0.4)
    p.put(horn(note(0)), 10, 0, 0.16, 0.4)
    p.finish("routing_loop_01", -20.5)


def victory():
    p = Piece(12)
    drone(p, [(-8, -5, -3), (-10, -7, -5), (-8, -5, -3), (-8, -5, -3)], 0.6, attack=0.5, bright=1000)
    for bar, f in [(0, -3), (1, 0), (4, -3), (8, 0)]:
        p.put(horn(note(f)), bar, 0, 0.24, -0.3 if bar % 2 else 0.3)
    p.beats("X-------X---X-X-", range(12), lambda: taiko(1.2), 0.8)
    p.beats("----x-x-----x-xx", range(2, 12), lambda: taiko(0.7), 0.45, 0.4)
    p.beats("x-x-x-x-x-xxx-x-", range(4, 12), shime, 0.15, -0.35)
    for bar in (4, 8):
        p.melody([(0, 2, 2), (2, 3, 1), (3, 5, 3), (6, 7, 2), (8, 7, 1), (9, 5, 1), (10, 3, 1), (11, 5, 4)], bar, flute, 0.24, 0.1)
    p.finish("victory_loop_01", -20.5, room=2.8)


def defeat():
    p = Piece(12, beat=0.9)
    drone(p, [(-10, -7), (-12, -9), (-9, -6), (-10, -7)], 0.55, attack=2.2, bright=420)
    p.melody(LAMENT, 0, flute, 0.28, 0.0)
    p.melody([(0, 3, 3), (3.5, 1, 2), (6, 0, 6)], 5, flute, 0.25, 0.0)
    p.melody([(0, 2, 2), (2, 1, 2), (4, -2, 6)], 9, flute, 0.22, 0.0)
    for bar in (0, 4, 8):
        p.put(taiko(1.45, 0.5), bar, 0, 0.5)
    p.finish("defeat_loop_01", -24, room=3.5, wet=0.6)


def charge():
    """The accent over a cavalry charge: two bars, played once."""
    p = Piece(3)
    p.beats("X--X--X-X-X-XXXX", [0], lambda: taiko(0.9), 0.9)
    p.put(taiko(1.4), 1, 0, 1.0)
    p.put(horn(note(0), 3.0), 0, 0, 0.25)
    p.put(strings([note(-10), note(-5), note(-3)], 2.6, attack=1.5, bright=1200), 0, 0, 0.7)
    p.buf[-SR // 2 :] *= np.linspace(1, 0, SR // 2)[:, None]
    p.finish("charge_accent_01", -18, wet=0.2)


if __name__ == "__main__":
    for piece in [menu, deployment, approach, skirmish, melee, losing, routing, victory, defeat, charge]:
        piece()
