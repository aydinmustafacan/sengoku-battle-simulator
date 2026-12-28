"""Composes the battle music into assets/audio/music.

    python tools/audio/fetch_sources.py    # once: the instruments
    python tools/audio/build_music.py [name...]

Original music in the miyako-bushi scale on D. The drums, strings, flute and
zither are sampled from CC0 libraries (see sources.py), the horagai is the
game's own. A Western flute with a scoop and some breath stands in for the
shakuhachi, and a Vietnamese zither for koto and shamisen: no free recordings
of the Japanese ones were found.

The battle's pieces (fight, losing, routing) come in layers, one file each,
which the game plays together and makes louder or softer with the fighting.
They share one tempo and length, so the game can fade from one to another in
step. A piece's layers have the same number.
"""

import re
import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import lfilter, resample_poly

import dsp
from sources import INSTRUMENTS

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


class Sampler:
    """The notes of a folder of recordings; any other is made from the nearest."""

    def __init__(self, folder, take="", over=3.0):
        # Notes are made as loud as each other over this many seconds.
        self.over = over
        self.notes = []
        for path in sorted((INSTRUMENTS / folder).glob("*.wav")):
            named = re.search(r"(?:^|_)([A-Ga-g])(#?)(\d)_", path.name)
            if named and take in path.name:
                step = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}[named[1].upper()]
                # Both libraries call middle C "C3".
                self.notes.append((12 * (int(named[3]) + 2) + step + len(named[2]), path))
        assert self.notes, f"no samples in {folder}: run fetch_sources.py"
        self.ready = {}

    def load(self, path):
        if path not in self.ready:
            x, sr = sf.read(path, always_2d=True)
            x = resample_poly(np.repeat(x, 2, axis=1) if x.shape[1] == 1 else x[:, :2], SR, sr, axis=0)
            loud = np.abs(x).max(axis=1)
            x = x[max(np.argmax(loud > 0.03 * loud.max()) - 40, 0) :]
            body = x[: int(self.over * SR)]
            self.ready[path] = x / np.sqrt((body**2).mean())
        return self.ready[path]

    def play(self, f, bend=None):
        """The note at `f` Hz. `bend` is a factor on the pitch, as a function of seconds."""
        midi = 69 + 12 * np.log2(f / 440)
        nearest = min(abs(n - midi) for n, _ in self.notes)
        near = [n for n in self.notes if abs(n[0] - midi) < nearest + 0.01]
        n, path = near[rng.integers(len(near))]
        x, ratio = self.load(path), 2 ** ((midi - n) / 12)
        if bend is None:
            return dsp.pitch(x, ratio)
        t = np.arange(int(len(x) / ratio)) / SR
        at = np.cumsum(ratio * bend(t))
        at = at[at < len(x) - 1]
        return np.stack([np.interp(at, np.arange(len(x)), x[:, c]) for c in range(2)], axis=1)


def hits(folder, pattern):
    """Unpitched strokes, softest first as named."""
    out = []
    for path in sorted((INSTRUMENTS / folder).glob("*.wav")):
        if re.search(pattern, path.name):
            x, sr = sf.read(path, always_2d=True)
            x = resample_poly(np.repeat(x, 2, axis=1) if x.shape[1] == 1 else x[:, :2], SR, sr, axis=0)
            loud = np.abs(x).max(axis=1)
            out.append(x[max(np.argmax(loud > 0.05 * loud.max()) - 20, 0) :] / loud.max())
    assert out, f"no samples in {folder}: run fetch_sources.py"
    return out


CELLO = Sampler("VSCO-2-CE/Strings/Cello Section/susvib", "_v3_")
VIOLA = Sampler("VSCO-2-CE/Strings/Viola Section/susvib", "_v2_")
BASS = Sampler("VSCO-2-CE/Strings/Solo Contrabass/SusVib", "_v3_")
FLUTE = Sampler("VSCO-2-CE/Woodwinds/Flute/expvib")
ZITHER = Sampler("VCSL/Chordophones/Zithers/Dan Tranh/Normal", "_f", over=0.4)
DRUMS = "VSCO-2-CE/VSCO 1 Percussion"
GIANT = hits(f"{DRUMS}/drums/other/ethnic/giant/mallet", "_f+_")
STICKS = hits(f"{DRUMS}/drums/other/ethnic/giant/sticks", "_(mf|f|fff)_")
RIM = hits(f"{DRUMS}/drums/other/ethnic/giant", "rimshot")
TENOR = hits(f"{DRUMS}/drums/tenor/tenor_higher", "_f+_")
GONG = hits(f"{DRUMS}/varMetal/Gong", "hit_(mf|f)")
WOOD = hits("VCSL/Idiophones/Struck Idiophones/Woodblock", "click_f")


def one_of(takes):
    return takes[rng.integers(len(takes))]


def taiko(size=1.0, hard=1.0):
    """The big drum; a smaller size is higher and shorter. Soft strokes are duller.

    The game's own strike, with the skin of another drum on top so that no two are alike.
    """
    x = dsp.pitch(TAIKO, 1 / size).copy()
    dsp.add(x, dsp.pitch(one_of(GIANT if hard < 0.8 else GIANT + STICKS), rng.uniform(0.97, 1.03) / size), 0, 0.7)
    return x if hard >= 1 else dsp.filt(x, "low", 500 + 3500 * hard, SR) * hard


def shime():
    """The small, tightly laced drum."""
    x = dsp.pitch(one_of(TENOR), rng.uniform(1.95, 2.05))[: int(0.22 * SR)]
    return dsp.fade(dsp.filt(x, "high", 250, SR), SR, 0.0005, 0.12) * 0.8


def rim():
    return one_of(RIM)


def wood(f=1.0):
    return dsp.pitch(one_of(WOOD), f)[: int(0.5 * SR)]


def gong(size=1.0, seconds=9.0):
    return dsp.fade(dsp.pitch(one_of(GONG), 1 / size)[: int(seconds * SR)], SR, 0.002, 3.0)


def flute(f, seconds, scoop=0.06):
    """Slides up into the note, as on a shakuhachi, with breath around it."""
    x = FLUTE.play(f, lambda t: 1 - scoop * np.exp(-t * 14))
    n = min(int(seconds * SR), len(x))
    x = x[:n]
    t = np.arange(n) / SR
    breath = dsp.filt(rng.standard_normal(n), "band", (f * 0.9, min(f * 3.2, SR * 0.45)), SR, 1)
    breath *= (0.16 + 0.5 * np.exp(-t * 16)) * np.minimum(t / 0.02, 1)
    return dsp.fade(x * 0.75 + breath[:, None], SR, 0.03, min(0.35, seconds / 2))


def koto(f, seconds=1.6, hard=1.0):
    x = ZITHER.play(f)[: int(seconds * SR)]
    return dsp.fade(x * 0.33 * hard, SR, 0.001, min(0.5, seconds / 2))


def held(x, seconds):
    """A bowed note as long as needed: its steady middle is repeated, one bow fading into the next."""
    n, start, end, over = int(seconds * SR), int(1.2 * SR), int(6.0 * SR), int(1.0 * SR)
    end = min(end, len(x) - 1)
    out, at = np.zeros((n + end + over, 2)), 0
    piece = x[:end]
    while True:
        y = piece.copy()
        y[-over:] *= np.sqrt(np.linspace(1, 0, over))[:, None]
        if at:
            y[:over] *= np.sqrt(np.linspace(0, 1, over))[:, None]
        out[at : at + len(y)] += y
        if at + len(y) - over >= n:
            return out[:n]
        at += len(y) - over
        piece = x[start:end]


def strings(freqs, seconds, attack=0.8, bright=700):
    """Low strings, slowly swelling."""
    n = int(seconds * SR)
    t = np.arange(n) / SR
    out = np.zeros((n, 2))
    for f in freqs:
        out += held((CELLO if f < 230 else VIOLA).play(f), seconds)
        if f < 100:
            out += 0.6 * held(BASS.play(f), seconds)
    env = np.minimum(t / attack, 1) * np.minimum((seconds - t) / min(attack, seconds / 2), 1)
    # The samples are softer in the highs than saws were.
    return dsp.filt(out, "low", bright * 2.5, SR) * env[:, None] / len(freqs) * 0.35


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
        self.layers = {}
        self.on("")

    def on(self, layer):
        """What follows goes into this layer, a file of its own."""
        n = int(round(self.bars * 4 * self.beat * SR))
        self.buf = self.layers.setdefault(layer, np.zeros((n, 2)))
        return self

    def put(self, sound, bar, beat=0.0, gain=1.0, pan=0.0, human=0.006):
        """Bars and beats count from 0. Tails past the end come back at the start."""
        if sound.ndim == 1:
            sound = dsp.stereo(sound, pan)
        elif pan:
            a = (pan + 1) * np.pi / 4
            sound = sound * [np.cos(a) * np.sqrt(2), np.sin(a) * np.sqrt(2)]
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

    def finish(self, name, number, rms_db, room=2.2, wet=0.35):
        """All layers together have the level `rms_db`, so they are balanced as they were written."""
        layers = {k: v for k, v in self.layers.items() if v.any()}
        done = {}
        for layer, buf in layers.items():
            done[layer] = dsp.loop_filt(dsp.reverb(buf, SR, rng, room, wet, 3500, wrap=True), "high", 32, SR)
        everything = np.sqrt((sum(done.values()) ** 2).mean())
        for layer, x in done.items():
            own = np.sqrt((x**2).mean())
            x = dsp.level(x, rms_db + 20 * np.log10(own / everything), peak=0.8).astype(np.float32)
            path = AUDIO / f"music/{name}{'_' + layer if layer else ''}_{number:02}.ogg"
            path.parent.mkdir(exist_ok=True)
            with sf.SoundFile(path, "w", SR, 2, format="OGG", subtype="VORBIS", compression_level=0.6) as f:
                for i in range(0, len(x), 8192):
                    f.write(x[i : i + 8192])
            print(f"{path.name}: {len(x) / SR:.2f} s, {path.stat().st_size // 1024} KB")


def drone(piece, chords, gain, **how):
    """One chord of low strings after another, evenly over the piece, overlapping a little."""
    bars = piece.bars / len(chords)
    for i, chord in enumerate(chords):
        piece.put(strings([note(d) for d in chord], bars * 4 * piece.beat + 1.2, **how), i * bars, 0, gain)


def pluck(f, _seconds):
    return koto(f)


BREATH = [(0, 2, 3), (3, 3, 1), (4, 5, 4.5), (10, 4, 1), (11, 3, 1), (12, 2, 3.5)]
ANSWER = [(0, 3, 2), (2, 2, 1), (3, 1, 1), (4, 0, 5), (10, 1, 1.5), (11.5, 0, 4)]
LAMENT = [(0, 5, 3.5), (4, 4, 1), (5, 3, 3), (9, 1, 1.5), (10.5, 0, 5)]
CALL = [(0, 0, 3), (3, 1, 1), (4, 2, 4), (9, 3, 1), (10, 2, 1), (11, 1, 1), (12, 0, 3.5)]
HIGH = [(0, 7, 3), (3.5, 6, 0.5), (4, 5, 4), (8.5, 6, 0.5), (9, 5, 1), (10, 3, 1.5), (12, 2, 3.5)]


def menu():
    p = Piece(12, beat=0.85)
    drone(p, [(-10, -7), (-9, -6), (-10, -7), (-8, -5)], 0.5, attack=2.0, bright=500)
    p.melody(BREATH, 0, flute, 0.30, -0.15)
    p.melody(ANSWER, 4, flute, 0.28, -0.15)
    p.melody(LAMENT, 8, flute, 0.26, -0.15)
    for bar, beat, d in [(3, 2, 0), (3, 3, 2), (7, 2, 3), (7, 2.5, 2), (7, 3, 0), (11, 2, -2), (11, 3, 0)]:
        p.put(koto(note(d), 2.2, 0.8), bar, beat, 0.22, 0.4)
    p.finish("menu_loop", 1, -23, room=3.2, wet=0.55)


def deployment():
    p = Piece(12, beat=0.75)
    drone(p, [(-10,), (-10, -7), (-10,), (-9, -7)], 0.35, attack=2.0, bright=350)
    for bar in range(0, 12, 2):
        p.put(taiko(1.25, 0.55), bar, 0, 0.55)
        p.put(taiko(1.25, 0.35), bar, 2.5, 0.4)
    for bar in range(1, 12, 4):  # the woodblock that quickens, as before a play begins
        for i in range(9):
            p.put(wood(), bar, 4 * (1 - 0.72**i), 0.14 + 0.016 * i, 0.5)
    p.melody([(0, 0, 4), (5, 2, 2.5)], 4, flute, 0.16, -0.3)
    p.melody([(0, 3, 4), (5, 0, 3)], 10, flute, 0.16, -0.3)
    p.finish("deployment_loop", 1, -25, room=2.8, wet=0.45)


def menu_2():
    p = Piece(12, beat=0.9)
    drone(p, [(-10, -7, -5), (-12, -9), (-9, -6), (-10, -7)], 0.45, attack=2.2, bright=480)
    for bar in range(0, 12, 2):  # the zither leads, the flute only answers
        run = [(0, 0), (0.5, 2), (1, 3), (2, 5), (3, 3)] if bar % 4 == 0 else [(0, 5), (0.5, 4), (1, 3), (2, 1), (3, 0)]
        for beat, d in run:
            p.put(koto(note(d), 3.0, 0.8), bar, beat, 0.24, 0.3)
        p.put(koto(note(run[0][1] - 5), 3.5, 0.8), bar, 0, 0.24, -0.1)
    p.melody(ANSWER, 5, flute, 0.24, -0.2)
    p.melody(CALL, 9, flute, 0.22, -0.2)
    p.put(gong(1.2), 0, 0, 0.10)
    p.finish("menu_loop", 2, -23, room=3.2, wet=0.55)


def deployment_2():
    p = Piece(12, beat=0.75)
    drone(p, [(-10, -7), (-10,), (-12, -9), (-10,)], 0.35, attack=2.0, bright=380)
    p.beats("X-----------.---", range(0, 12, 2), lambda: taiko(1.3, 0.5), 0.5)
    p.beats("------.---.-----", range(1, 12, 2), rim, 0.10, 0.45)
    for bar in (2, 6, 10):
        for beat, d in [(0, 0), (1.5, 1), (2, 0), (3, -2)]:
            p.put(koto(note(d), 2.6, 0.7), bar, beat, 0.22, 0.35)
    p.put(horn(note(-5)), 4, 0, 0.07, -0.5)
    p.melody([(0, 2, 4), (5, 1, 1), (6, 0, 4)], 7, flute, 0.15, -0.3)
    p.finish("deployment_loop", 2, -25, room=2.8, wet=0.45)


def fight():
    """The first of three: the steady advance."""
    p = Piece(BARS)
    drone(p.on("strings"), [(-10, -7), (-9, -6), (-10, -7), (-7, -5)], 0.6, attack=0.6, bright=700)
    p.on("pulse").beats("X---------x-----", range(BARS), lambda: taiko(1.2, 0.8), 0.8)
    p.beats("------.-------.-", range(BARS), lambda: taiko(0.7, 0.6), 0.4, 0.4)
    p.beats("----.-------x---", range(2, BARS), wood, 0.16, -0.5)
    p.on("drums").beats("---x--X-X--x-xX-", range(BARS), lambda: taiko(1.1), 0.7)
    p.beats("x-xxx-xxx-xxxxxx", range(BARS), shime, 0.20, 0.4)
    p.beats("--X---X---X--XX-", range(BARS), lambda: taiko(0.62), 0.40, -0.45)
    p.beats("X-X-X-X-XXXXXXXX", [5, 11], lambda: taiko(0.8), 0.55, 0.2)
    p.on("flute").melody([(0, 0, 3), (3, 1, 3)], 0, flute, 0.20, 0.25)
    p.melody(BREATH, 3, flute, 0.20, 0.25)
    p.melody([(0, 2, 2), (2, 1, 2), (4, 0, 6)], 8, flute, 0.20, 0.25)
    p.on("pluck")
    riff = [(0, 0, 0.5), (0.75, 0, 0.5), (1.5, 1, 0.5), (2, 0, 1), (3, -2, 0.5), (3.5, -1, 0.5)]
    lift = [(0, 2, 0.5), (0.75, 2, 0.5), (1.5, 3, 0.5), (2, 2, 1), (3, 1, 0.5), (3.5, 0, 0.5)]
    for bar in range(BARS):
        p.melody(lift if bar % 4 == 2 else riff, bar, pluck, 0.24, -0.2)
    p.put(horn(note(-5)), 0, 0, 0.12, -0.3)
    p.put(horn(note(-2)), 6, 0, 0.12, 0.3)
    p.finish("fight", 1, -19.5, room=1.9, wet=0.3)


def fight_2():
    """Darker: a stalking pulse on two drums, and a zither that never settles."""
    p = Piece(BARS)
    drone(p.on("strings"), [(-10, -7), (-10, -9), (-12, -9), (-10, -7), (-8, -6), (-10, -7)], 0.65, attack=0.4, bright=800)
    p.on("pulse").beats("X-----x---------", range(BARS), lambda: taiko(1.35, 0.8), 0.85)
    p.beats("----------.--.--", range(BARS), lambda: taiko(0.85, 0.6), 0.45, -0.35)
    p.beats("--------.-------", range(1, BARS, 2), rim, 0.12, 0.5)
    p.put(gong(1.0), 0, 0, 0.16)
    p.on("drums").beats("X--X--X---X-X---", range(BARS), lambda: taiko(1.0), 0.65, 0.1)
    p.beats("--x---x-x---x-xx", range(BARS), lambda: taiko(0.6), 0.42, 0.45)
    p.beats("xxx-xxx-xxx-x-x-", range(BARS), shime, 0.20, -0.4)
    p.beats("X---X---X-X-XXXX", [3, 7, 11], lambda: taiko(0.75), 0.55, -0.2)
    p.beats("----X-------X---", range(BARS), rim, 0.14, 0.5)
    p.on("flute").melody(LAMENT, 1, flute, 0.19, -0.25)
    p.melody(CALL, 6, flute, 0.19, -0.25)
    p.melody([(0, 1, 2), (2, 0, 4)], 10, flute, 0.18, -0.25)
    p.on("pluck")
    walk = [(0, 0, 1), (0.5, 0, 1), (1, 1, 1), (1.5, 0, 1), (2, 3, 1), (2.5, 2, 1), (3, 1, 1), (3.5, 0, 1)]
    fall = [(0, -2, 1), (1, 0, 1), (1.5, 0, 1), (2.5, 1, 1), (3, -2, 1)]
    for bar in range(0, BARS, 2):
        p.melody(walk, bar, pluck, 0.22, 0.2)
        p.melody(fall, bar + 1, pluck, 0.22, 0.2)
    p.put(horn(note(-5)), 4, 0, 0.12, 0.35)
    p.finish("fight", 2, -19.5, room=1.9, wet=0.3)


def fight_3():
    """Broad: long lines, and drums that answer each other across the field."""
    p = Piece(BARS)
    drone(p.on("strings"), [(-8, -5), (-10, -7), (-9, -6), (-10, -7)], 0.65, attack=0.9, bright=850)
    p.on("pulse").beats("X-------x-------", range(BARS), lambda: taiko(1.25, 0.85), 0.8)
    p.beats("------------..x-", range(BARS), lambda: taiko(0.9, 0.6), 0.4, 0.35)
    p.beats("--.-------.-----", range(0, BARS, 2), wood, 0.15, 0.5)
    p.on("drums").beats("X-xxX---X-xxX---", range(0, BARS, 2), lambda: taiko(0.95), 0.65, -0.5)
    p.beats("----X-xxX---X-xx", range(1, BARS, 2), lambda: taiko(0.85), 0.65, 0.5)
    p.beats("X-x-x-x-X-x-x-xx", range(BARS), shime, 0.20, 0.3)
    p.beats("X---------------", range(0, BARS, 4), lambda: taiko(1.5), 0.9)
    p.beats("XXXXXXXXX-X-X---", [3, 11], lambda: taiko(0.65), 0.45, -0.1)
    p.on("flute").melody(HIGH, 0, flute, 0.17, 0.2)
    p.melody(ANSWER, 5, flute, 0.20, 0.2)
    p.melody([(0, 3, 2), (2, 2, 2), (4, 0, 5)], 9, flute, 0.19, 0.2)
    p.on("pluck")
    figure = [(0, 2, 1), (0.5, 3, 1), (1, 5, 1), (2, 3, 1), (2.5, 2, 1), (3, 3, 1)]
    for bar in range(BARS):
        shift = [0, 0, -1, -2][bar % 4]
        p.melody([(b, d + shift, n) for b, d, n in figure], bar, pluck, 0.21, -0.25)
        p.put(koto(note(-5 if bar % 4 < 2 else -6), 2.4), bar, 0, 0.22, -0.1)
    p.put(horn(note(-3)), 8, 0, 0.13, -0.35)
    p.finish("fight", 3, -19.5, room=2.2, wet=0.33)


def losing():
    p = Piece(BARS)
    drone(p.on("strings"), [(-10, -9), (-10, -7), (-12, -9), (-10, -9)], 0.75, attack=0.7, bright=650)
    p.on("drums").beats("X-x-----X-x-----", range(BARS), lambda: taiko(1.35), 0.8)  # a heartbeat
    p.beats("x..x..x..x..x.x.", range(BARS), lambda: taiko(0.7, 0.5), 0.3, 0.4)
    p.beats("X-X-X-X-X-X-X-X-", [3, 7, 11], shime, 0.16, -0.3)
    p.on("flute").melody(LAMENT, 0, flute, 0.26, -0.2)
    p.melody([(0, 6, 2), (2, 5, 2), (4, 4, 1.5), (6, 3, 5), (12, 1, 3.5)], 6, flute, 0.26, -0.2)
    p.finish("losing", 1, -21)


def losing_2():
    p = Piece(BARS)
    drone(p.on("strings"), [(-12, -9), (-10, -9), (-10, -7), (-12, -9)], 0.8, attack=1.0, bright=600)
    p.on("drums").beats("X-----------x---", range(BARS), lambda: taiko(1.45), 0.85)
    p.beats("--..x-..--..x-..", range(BARS), lambda: taiko(0.8, 0.55), 0.35, -0.35)
    p.beats("X-------X---X-XX", [5, 11], lambda: taiko(0.9), 0.55, 0.2)
    p.on("flute").melody([(0, 4, 3), (3, 3, 1), (4, 1, 4), (9, 0, 5)], 0, flute, 0.26, 0.15)
    p.melody(LAMENT, 4, flute, 0.24, 0.15)
    p.melody([(0, 3, 2), (2, 1, 2), (4, 0, 2), (6, -2, 6)], 8, flute, 0.26, 0.15)
    for bar in (3, 7, 11):
        for beat, d in [(0, 1), (1, 0), (2.5, -2)]:
            p.put(koto(note(d), 3.0, 0.8), bar, beat, 0.22, -0.3)
    p.put(gong(1.25), 0, 0, 0.14)
    p.finish("losing", 2, -21)


TRIUMPH = [(0, 2, 1.5), (1.5, 3, 0.5), (2, 5, 2), (4, 7, 1.5), (5.5, 5, 0.5), (6, 3, 2)]
PURSUIT = [(0, 5, 1), (1, 5, 0.5), (1.5, 3, 0.5), (2, 2, 2), (4, 3, 1), (5, 5, 1), (6, 7, 2)]


def routing(number=1, tune=TRIUMPH):
    p = Piece(BARS)
    # On G, whose fifth and octave sound open and sure.
    chords = [(-8, -5), (-8, -5), (-10, -7), (-8, -5)] if number == 1 else [(-8, -5), (-10, -7), (-8, -5), (-8, -5, -3)]
    drone(p.on("strings"), chords, 0.6, attack=0.4, bright=900)
    p.on("drums").beats("X---X-x-X---X-xx" if number == 1 else "X-x-X---X-x-X-X-", range(BARS), lambda: taiko(1.05), 0.75)
    p.beats("X-xxX-xxX-xxX-xx" if number == 1 else "X-X-xxX-X-X-xxxx", range(BARS), shime, 0.20, 0.35)
    p.beats("----X-------X---", range(BARS), wood, 0.18, -0.5)
    p.on("tune")
    for bar in (0, 4, 8):
        p.melody(tune, bar, flute, 0.24, -0.2)
        p.melody([(b, d, 1) for b, d, _ in tune], bar + 2, pluck, 0.26, 0.25)
    p.put(horn(note(-3)), 2, 0, 0.14, -0.4)
    p.put(horn(note(0)), 10, 0, 0.14, 0.4)
    p.finish("routing", number, -20.5)


def routing_2():
    routing(2, PURSUIT)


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
    p.finish("victory_loop", 1, -20.5, room=2.8)


def defeat():
    p = Piece(12, beat=0.9)
    drone(p, [(-10, -7), (-12, -9), (-9, -6), (-10, -7)], 0.55, attack=2.2, bright=420)
    p.melody(LAMENT, 0, flute, 0.28, 0.0)
    p.melody([(0, 3, 3), (3.5, 1, 2), (6, 0, 6)], 5, flute, 0.25, 0.0)
    p.melody([(0, 2, 2), (2, 1, 2), (4, -2, 6)], 9, flute, 0.22, 0.0)
    for bar in (0, 4, 8):
        p.put(taiko(1.45, 0.5), bar, 0, 0.5)
    p.finish("defeat_loop", 1, -24, room=3.5, wet=0.6)


def victory_2():
    p = Piece(12)
    drone(p, [(-8, -5, -3), (-8, -5), (-10, -7, -5), (-8, -5, -3)], 0.6, attack=0.7, bright=1000)
    p.put(horn(note(-3)), 0, 0, 0.2, 0.3)
    p.put(gong(0.9), 0, 0, 0.14)
    p.beats("X---X---X-x-X---", range(12), lambda: taiko(1.15), 0.75)
    p.beats("x-xxx-x-x-xxx-x-", range(2, 12), shime, 0.17, 0.35)
    for bar in (2, 6):
        p.melody(PURSUIT, bar, flute, 0.24, 0.1)
        p.melody([(b, d, 1) for b, d, _ in PURSUIT], bar + 2, pluck, 0.26, -0.2)
    p.melody([(0, 7, 2), (2, 5, 1), (3, 3, 1), (4, 5, 4)], 10, flute, 0.24, 0.1)
    p.finish("victory_loop", 2, -20.5, room=2.8)


def defeat_2():
    p = Piece(12, beat=0.9)
    drone(p, [(-12, -9), (-10, -7), (-10, -9), (-12, -9)], 0.5, attack=2.4, bright=400)
    for bar, notes in [(0, [(0, 5), (1.5, 4), (3, 3)]), (3, [(0, 3), (1.5, 1), (3, 0)]), (7, [(0, 1), (2, 0)]), (10, [(0, -2), (2, -5)])]:
        for beat, d in notes:
            p.put(koto(note(d), 4.0, 0.8), bar, beat, 0.26, 0.2)
    p.melody([(0, 3, 3), (4, 1, 2), (7, 0, 6)], 4, flute, 0.24, -0.15)
    p.put(gong(1.35), 0, 0, 0.12)
    p.finish("defeat_loop", 2, -24, room=3.5, wet=0.6)


def charge():
    """The accent over a cavalry charge: two bars, played once."""
    p = Piece(3)
    p.beats("X--X--X-X-X-XXXX", [0], lambda: taiko(0.9), 0.9)
    p.put(taiko(1.4), 1, 0, 1.0)
    p.put(horn(note(0), 3.0), 0, 0, 0.25)
    p.put(strings([note(-10), note(-5), note(-3)], 2.6, attack=1.5, bright=1200), 0, 0, 0.7)
    p.buf[-SR // 2 :] *= np.linspace(1, 0, SR // 2)[:, None]
    p.finish("charge_accent", 1, -18, wet=0.2)


PIECES = [menu, menu_2, deployment, deployment_2, fight, fight_2, fight_3, losing, losing_2, routing, routing_2]
PIECES += [victory, victory_2, defeat, defeat_2, charge]

if __name__ == "__main__":
    for piece in PIECES:
        if not sys.argv[1:] or piece.__name__ in sys.argv[1:]:
            rng = np.random.default_rng([1615, sum(map(ord, piece.__name__))])
            piece()
