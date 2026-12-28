"""Synthesises the sounds of battles at sea into assets/audio/sea.

    python tools/audio/build_sea.py

Water, gulls and creaking timber are made from noise and filters. Guns, bombs
and collisions are made of recordings the game already has, slowed down and
layered. The loops have no seam; see build_ambience.py.
"""

from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

import dsp
from build_ambience import AUDIO, N, SECONDS, SR, chirp, noise, scatter, swell, wind, write

rng = np.random.default_rng(1576)
SEA = AUDIO / "sea"


def recording(name):
    x, sr = sf.read(AUDIO / f"{name}.ogg")
    x = x if x.ndim == 1 else x.mean(axis=1)
    return resample_poly(x, SR, sr)


def hiss(seconds, band, attack, sharp):
    """A burst of noise that rises for `attack` seconds and then dies away."""
    n = int(seconds * SR)
    t = np.arange(n) / SR
    x = dsp.filt(rng.standard_normal(n), "band", band, SR)
    return x / x.std() * np.minimum(t / attack, 1) * np.exp(-sharp * np.maximum(t - attack, 0))


def put(parts, seconds):
    """Mixes (sound, second, gain) into one mono sound."""
    out = np.zeros(int(seconds * SR))
    for x, at, gain in parts:
        dsp.add(out, x, at * SR, gain)
    return out


# ---- Loops


def waves():
    """Open water: a slow surge, and wavelets that slap."""
    x = dsp.loop_filt(noise(), "band", (70, 420), SR, 1) * swell(0.35, 1.0, (3, 4, 5, 7)) ** 1.5
    x += 0.5 * dsp.loop_filt(noise(), "band", (500, 3200), SR, 1) * swell(0.08, 1.0, (3, 5, 7, 11)) ** 2.5
    laps = np.zeros((N, 2))
    scatter(laps, 2.2, lambda: dsp.pitch(hiss(0.5, (300, 1800), 0.05, 9), rng.uniform(0.6, 1.2)), (0.05, 0.3))
    return x + 0.6 * laps + 0.25 * wind(420, 0.4)


def gulls():
    """Black-tailed gulls, which mew like cats."""
    x = np.zeros((N, 2))

    def mew():
        f = rng.uniform(900, 1250)
        cry = chirp([f, f * 1.45, f * 1.35, f * 0.95], rng.uniform(0.45, 0.8), 0.02)
        t = np.arange(len(cry)) / SR
        rough = np.sin(2 * np.pi * np.cumsum(np.full(len(cry), f * 2.7)) / SR) * np.sin(np.pi * t / t[-1])
        return np.concatenate([cry + 0.25 * rough * np.abs(cry), np.zeros(SR // 8)])

    scatter(x, 0.35, lambda: np.tile(mew(), rng.integers(1, 4)), (0.15, 0.8))
    return dsp.reverb(dsp.loop_filt(x, "band", (700, 5000), SR, 1), SR, rng, 1.2, 0.35, 3000, wrap=True)


def rowing():
    """Many oars in time: the looms creak, blades bite, water runs off them."""
    x = np.zeros((N, 2))
    strokes = 8
    for k in range(strokes):
        at = k * SECONDS / strokes
        for _ in range(10):  # nobody is quite together
            late = abs(rng.normal(0, 0.07))
            pan = rng.uniform(-0.8, 0.8)
            dsp.add(x, dsp.stereo(creak(0.35, rng.uniform(170, 330)), pan), (at + late) * SR, 0.18, wrap=True)
            dsp.add(x, dsp.stereo(hiss(0.9, (250, 1500), 0.16, 5), pan), (at + 0.35 + late) * SR, 0.10, wrap=True)
            dsp.add(x, dsp.stereo(hiss(0.5, (1500, 6000), 0.03, 9), pan), (at + 1.35 + late) * SR, 0.03, wrap=True)
            thump = dsp.filt(hiss(0.12, (90, 400), 0.005, 40), "low", 500, SR)
            dsp.add(x, dsp.stereo(thump, pan), (at + 0.3 + late) * SR, 0.12, wrap=True)
    return x


# ---- Timber


def creak(seconds, pitch):
    """Wood that sticks and slips: a train of clicks through a few resonances."""
    n = int(seconds * SR)
    t = np.linspace(0, 1, n)
    rate = pitch * (0.22 + 0.25 * np.sin(np.pi * t) + 0.05 * np.sin(2 * np.pi * rng.uniform(1, 3) * t))
    phase = np.cumsum(rate) / SR
    clicks = np.diff(np.floor(phase + 0.12 * np.interp(t, np.linspace(0, 1, 40), rng.standard_normal(40))), prepend=0).clip(0, 1)
    x = sum(dsp.filt(clicks, "band", (pitch * r * 0.93, pitch * r * 1.07), SR) * g for r, g in [(1.0, 1.0), (2.3, 0.8), (3.9, 0.5), (6.1, 0.25)])
    return x / max(np.abs(x).max(), 1e-9) * np.sin(np.pi * t) ** 0.6


def hull_creak(k):
    long = creak(rng.uniform(0.9, 1.5), [120, 165, 95, 210][k])
    short = creak(0.35, [240, 150, 190, 300][k])
    return put([(long, 0.0, 1.0), (short, rng.uniform(0.9, 1.3), 0.6)], 2.0)


def crash(k):
    """Hull against hull."""
    parts = [(dsp.pitch(recording(f"detail/wood_break_0{1 + (k + i) % 5}"), 0.5 + 0.12 * i), 0.05 * i, 0.9 - 0.2 * i) for i in range(3)]
    thud = hiss(0.7, (35, 160), 0.01, 7)
    return put(parts + [(thud / np.abs(thud).max(), 0.0, 0.8), (creak(0.9, 130 + 25 * k), 0.35, 0.35)], 2.0)


# ---- Fire


def boom(seconds, low, sharp):
    t = np.arange(int(seconds * SR)) / SR
    f = low * (1 + 1.6 * np.exp(-t * 18))
    return np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-sharp * t) * np.minimum(t * 400, 1)


def cannon(k):
    """An ōzutsu: a matchlock's crack, an octave lower, with its weight under it."""
    shot = dsp.pitch(recording(f"combat/matchlock_fire_0{2 + k}"), 0.48 + 0.04 * k)
    roll = hiss(2.2, (45, 380), 0.03, 2.4)
    return put([(shot / np.abs(shot).max(), 0.0, 0.9), (boom(1.2, 44 + 4 * k, 4.5), 0.0, 0.9), (roll / np.abs(roll).max(), 0.04, 0.5)], 2.6)


def horoku(k):
    """A clay firebomb: a sharp crack, shards that fly, fire that takes hold."""
    crack = dsp.pitch(recording(f"combat/matchlock_fire_0{3 + k % 4}"), 0.72 + 0.05 * k)
    parts = [(crack / np.abs(crack).max(), 0.0, 1.0), (boom(0.7, 62 + 6 * k, 7), 0.0, 0.7)]
    for _ in range(24):
        ping = hiss(0.05, (1800, 6500), 0.001, 90)
        parts.append((ping / np.abs(ping).max(), rng.uniform(0.05, 0.7), rng.uniform(0.03, 0.16)))
    flare = hiss(1.5, (200, 1600), 0.12, 2.6)
    return put(parts + [(flare / np.abs(flare).max(), 0.1, 0.35)], 1.9)


def splash(k):
    """A man, or what is left of a mast."""
    size = [1.0, 0.8, 1.15, 0.9][k]
    parts = [(hiss(0.35, (120, 700), 0.01, 11), 0.0, 1.0), (hiss(0.9, (700, 5000), 0.05, 5), 0.04, 0.5), (hiss(0.8, (400, 2500), 0.2, 5), 0.3, 0.25)]
    x = put(parts, 1.4)
    for _ in range(18):
        f, n = rng.uniform(300, 900), int(0.06 * SR)
        t = np.arange(n) / SR
        dsp.add(x, np.sin(2 * np.pi * (f * t + f * 5 * t * t)) * np.exp(-t * 60), rng.uniform(0.15, 1.1) * SR, rng.uniform(0.2, 0.7))
    return dsp.pitch(x, 1 / size)


def one_shot(name, x, rms_db):
    x = dsp.fade(dsp.level(x, rms_db, 0.9), SR, 0.001, 0.15).astype(np.float32)
    path = SEA / f"{name}.ogg"
    sf.write(path, x, SR, format="OGG", subtype="VORBIS")
    print(f"{path.name}: {len(x) / SR:.2f} s, {path.stat().st_size // 1024} KB")


if __name__ == "__main__":
    SEA.mkdir(exist_ok=True)
    for make in [waves, gulls, rowing]:
        write(SEA / f"{make.__name__}_loop_01.ogg", make(), -24)
    for make, name, many, rms_db in [
        (hull_creak, "hull_creak", 4, -24),
        (crash, "crash", 4, -18),
        (cannon, "cannon", 3, -16),
        (horoku, "horoku", 4, -17),
        (splash, "splash", 4, -22),
    ]:
        for k in range(many):
            one_shot(f"{name}_{k + 1:02}", make(k), rms_db)
