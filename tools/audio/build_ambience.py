"""Synthesises the environment loops into assets/audio/ambience, and wet footsteps into movement.

    python tools/audio/build_ambience.py

Every loop is circular: noise is filtered settled and events near the end ring
on at the start, so there is no seam. The camp also uses recorded cues.
"""

from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

import dsp

SR = 32000
SECONDS = 20
N = SR * SECONDS
AUDIO = Path(__file__).resolve().parents[2] / "assets/audio"
rng = np.random.default_rng(1600)
T = np.arange(N) / SR


def recording(name):
    x, sr = sf.read(AUDIO / f"{name}.wav")
    return resample_poly(x, SR, sr, axis=0)


def noise():
    return rng.standard_normal((N, 2))


def swell(low, high, waves=(1, 2, 3, 5)):
    """A slow random curve between `low` and `high` that repeats with the loop."""
    y = sum(np.sin(2 * np.pi * (w * T / SECONDS + rng.random())) / (i + 1) for i, w in enumerate(waves))
    y = (y - y.min()) / (y.max() - y.min())
    return (low + (high - low) * y)[:, None]


def wind(cut, gust_low):
    body = dsp.loop_filt(noise(), "band", (90, cut), SR, 1)
    whistle = dsp.loop_filt(noise(), "band", (cut, cut * 1.5), SR, 2)
    return body * swell(gust_low, 1) + 0.35 * whistle * swell(0, 1, (2, 3, 5, 7))


def scatter(buf, per_second, make, gain=(0.2, 1.0)):
    for _ in range(int(per_second * SECONDS)):
        dsp.add(buf, dsp.stereo(make(), rng.uniform(-0.9, 0.9)), rng.integers(N), rng.uniform(*gain), wrap=True)


def burst(seconds, band, sharp=6.0):
    n = int(seconds * SR)
    t = np.arange(n) / n
    return dsp.filt(rng.standard_normal(n), "band", band, SR) * np.exp(-sharp * t) * np.minimum(t * 30, 1)


def chirp(freqs, seconds, trill=0.0):
    n = int(seconds * SR)
    t = np.arange(n) / SR
    f = np.interp(np.linspace(0, len(freqs) - 1, n), np.arange(len(freqs)), freqs)
    f = f * (1 + trill * np.sin(2 * np.pi * 28 * t))
    p = 2 * np.pi * np.cumsum(f) / SR
    return (np.sin(p) + 0.15 * np.sin(2 * p)) * np.sin(np.pi * t / seconds) ** 1.5


def drop():
    f = rng.uniform(900, 3200)
    n = int(0.04 * SR)
    t = np.arange(n) / SR
    return np.sin(2 * np.pi * (f * t + f * 4 * t * t)) * np.exp(-t * rng.uniform(80, 200))


def grass():
    x = wind(700, 0.35)
    rustle = dsp.loop_filt(noise(), "band", (2500, 7000), SR, 1) * swell(0, 0.5, (3, 4, 7, 11)) ** 2
    insects = np.zeros((N, 2))
    for f, pan, rate in [(4300, -0.7, 19), (4900, 0.5, 23), (5600, 0.9, 31)]:
        pulse = np.maximum(np.sin(2 * np.pi * rate * T), 0) ** 3
        insects += dsp.stereo(np.sin(2 * np.pi * f * T) * pulse, pan) * swell(0, 1, (1, 3, 4)) ** 2
    return x + rustle + 0.06 * insects


def leaves():
    x = 0.5 * wind(500, 0.4)
    x += dsp.loop_filt(noise(), "band", (1500, 6000), SR, 1) * swell(0.15, 1.0, (2, 3, 5, 8)) ** 1.5
    scatter(x, 1.2, lambda: burst(rng.uniform(0.03, 0.12), (400, 2500), 9), (0.3, 1.2))  # branches
    return x


def birds():
    x = np.zeros((N, 2))

    def warbler():  # the uguisu's "hoo-hokekyo"
        song = [chirp([1750, 1760], 0.75), np.zeros(SR // 25), chirp([2300, 3300, 2500], 0.14), chirp([3500, 2500, 3900], 0.2), chirp([3200, 2200], 0.18)]
        return np.concatenate(song)

    def tit():
        note = np.concatenate([chirp([4200, 4800], 0.09), np.zeros(SR // 20), chirp([3500, 3300], 0.12), np.zeros(SR // 12)])
        return np.tile(note, rng.integers(2, 5))

    scatter(x, 0.15, warbler, (0.5, 0.9))
    scatter(x, 0.4, tit, (0.15, 0.4))
    scatter(x, 0.3, lambda: chirp([2900, 3600, 2700], 0.35, 0.09), (0.15, 0.4))
    return dsp.reverb(x, SR, rng, 1.6, 0.35, 5000, wrap=True)


def river():
    x = dsp.loop_filt(noise(), "band", (250, 1400), SR, 1) * swell(0.7, 1.0, (3, 5, 9))
    x += 0.4 * dsp.loop_filt(noise(), "band", (1800, 6000), SR, 1) * swell(0.5, 1.0, (4, 7, 11))
    bubbles = np.zeros((N, 2))
    scatter(bubbles, 45, lambda: dsp.pitch(drop(), rng.uniform(0.25, 0.5)), (0.1, 0.6))
    return x + bubbles


def mountain():
    x = wind(420, 0.2) * 1.2
    howl = np.zeros((N, 2))
    for f, pan in [(310, -0.5), (465, 0.4), (620, 0.0)]:
        howl += dsp.stereo(dsp.loop_filt(rng.standard_normal(N), "band", (f * 0.97, f * 1.03), SR, 2), pan) * swell(0, 1, (1, 2, 5)) ** 2
    return dsp.reverb(x + 2.0 * howl, SR, rng, 2.5, 0.5, 2500, wrap=True)


def rain():
    x = dsp.loop_filt(noise(), "band", (900, 9000), SR, 1) * swell(0.75, 1.0)
    x += 0.4 * dsp.loop_filt(noise(), "band", (200, 700), SR, 1)
    drops = np.zeros((N, 2))
    scatter(drops, 130, drop, (0.2, 1.3))
    return x + drops


def crickets():
    x = 0.12 * wind(400, 0.3)
    for f, pan, rate in [(3900, -0.8, 2.2), (4150, 0.3, 1.7), (4420, 0.8, 2.6), (3650, -0.2, 1.3)]:
        beats = round(rate * SECONDS)
        at = (T * beats / SECONDS + rng.random()) % 1
        gate = (at < 0.45) * np.sin(np.pi * np.clip(at / 0.45, 0, 1))
        trill = 0.5 + 0.5 * np.sin(2 * np.pi * round(34 * SECONDS) / SECONDS * T)
        x += dsp.stereo(0.05 * np.sin(2 * np.pi * f * T) * gate * trill, pan) * swell(0.3, 1.0)
    return x


def camp():
    """An army standing ready: armour, tack, a horse now and then, far drums."""
    x = np.zeros((N, 2))
    cues = {"feedback/select_infantry_01": 0.45, "feedback/order_formation_01": 0.35, "feedback/select_cavalry_01": 0.25, "feedback/order_move_01": 0.3}
    for name, rate in cues.items():
        sound = recording(name)
        scatter(x, rate, lambda s=sound: dsp.filt(dsp.pitch(s.mean(axis=1), rng.uniform(0.85, 1.15)), "low", 3500, SR), (0.4, 1.0))
    x = dsp.reverb(x, SR, rng, 1.2, 0.5, 2500, wrap=True)
    return x / np.sqrt((x**2).mean()) + 0.25 * wind(400, 0.4)


def rumble():
    """A battle beyond the hill: everything sharp is gone."""
    x = np.zeros((N, 2))
    far = [("combat/katana_clash_01", 5.0, 0.6), ("combat/matchlock_volley_01", 0.35, 1.2), ("combat/katana_armour_01", 4.0, 0.6), ("feedback/order_charge_01", 1.2, 0.8)]
    for name, rate, loud in far:
        sound = recording(name).mean(axis=1)
        scatter(x, rate, lambda s=sound: dsp.pitch(s, rng.uniform(0.75, 1.05)), (0.3 * loud, loud))
    x = dsp.loop_filt(x, "low", 900, SR)
    x = dsp.reverb(x, SR, rng, 2.2, 0.9, 1200, wrap=True)
    roar = dsp.loop_filt(noise(), "band", (60, 380), SR, 1) * swell(0.5, 1.0)
    return x / np.sqrt((x**2).mean()) + 0.5 * roar / np.sqrt((roar**2).mean())


def embers():
    x = 0.6 * wind(350, 0.3)
    x += 0.25 * dsp.loop_filt(noise(), "band", (120, 500), SR, 1) * swell(0.4, 1.0, (5, 9, 13))
    scatter(x, 9, lambda: burst(rng.uniform(0.004, 0.02), (1500, 7000), 5), (0.3, 2.2))
    scatter(x, 0.12, lambda: dsp.filt(recording("feedback/select_infantry_01").mean(axis=1), "low", 1800, SR), (0.5, 1.0))
    return x


def wet_march():
    """The recorded march with a splash under every step."""
    x = recording("movement/infantry_march_loop_01")
    step = np.abs(x).mean(axis=1)
    env = dsp.loop_filt(step, "low", 14, SR)
    env = np.clip(env / env.max(), 0, 1)[:, None]
    n = len(x)
    splash = dsp.loop_filt(rng.standard_normal((n, 2)), "band", (700, 5200), SR, 1) * env**1.5
    squelch = dsp.loop_filt(rng.standard_normal((n, 2)), "band", (180, 600), SR, 1) * env
    return x / np.sqrt((x**2).mean()) + 1.6 * splash / np.sqrt((splash**2).mean()) + 0.8 * squelch / np.sqrt((squelch**2).mean())


def write(path, x, rms_db):
    x = dsp.level(x, rms_db).astype(np.float32)
    with sf.SoundFile(path, "w", SR, 2, format="OGG", subtype="VORBIS", compression_level=0.6) as f:
        for i in range(0, len(x), 8192):  # libsndfile overflows its stack on long Vorbis writes
            f.write(x[i : i + 8192])
    print(f"{path.name}: {len(x) / SR:.2f} s, {path.stat().st_size // 1024} KB")


if __name__ == "__main__":
    (AUDIO / "ambience").mkdir(exist_ok=True)
    for make in [wind, grass, leaves, birds, river, mountain, rain, crickets, camp, rumble, embers]:
        x = make(600, 0.3) if make is wind else make()
        write(AUDIO / f"ambience/{make.__name__}_loop_01.ogg", x, -24)
    write(AUDIO / "movement/infantry_march_wet_loop_01.ogg", wet_march(), -24)
