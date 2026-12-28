"""Cuts and layers the sounds of the fighting from CC0 recordings into assets/audio.

    python tools/audio/fetch_sources.py    # once
    python tools/audio/build_battle.py [name...]

Most recordings are film effects of the 1930s to 1980s, and the tapes hold more
than the effect: a slate, a director. `avoid` names the seconds where someone
speaks. Crowds are built of many voices, shifted in pitch and time, so that no
word can be made out; whoever fights here didn't shout in English.

The files numbered 01 of the older weapons aren't made here: they are the game's
first sounds (see CREDITS.md). New variations are made as loud as they are.
"""

import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

import dsp
from sources import LOCAL

SR = 32000
AUDIO = Path(__file__).resolve().parents[2] / "assets/audio"
RECORDINGS = LOCAL / "recordings"
rng = np.random.default_rng(1600)
cache = {}


def tape(name, clean=1.0):
    """A recording by a part of its file name, mono, freed of hiss."""
    if (name, clean) not in cache:
        found = [p for p in RECORDINGS.glob("*/*.wav") if name in p.name]
        assert len(found) == 1, f"{name}: {[p.name for p in found]}; run fetch_sources.py"
        x, sr = sf.read(found[0], always_2d=True)
        x = resample_poly(x.mean(axis=1), SR, sr)
        x = dsp.filt(x, "high", 45, SR)
        if clean:
            x = dsp.denoise(x, SR, clean)
        cache[name, clean] = x / np.abs(x).max()
    return cache[name, clean]


def events(x, longest, avoid=(), gap=0.25, tail=-32):
    """The separate sounds in a recording, loudest first: from each sharp rise to where it has died away."""
    n = SR // 100
    e = 20 * np.log10(np.sqrt((x[: len(x) // n * n].reshape(-1, n) ** 2).mean(axis=1)) + 1e-6)
    before = np.array([e[max(i - 12, 0) : max(i - 1, 1)].max() for i in range(len(e))])
    rise = np.flatnonzero((e - before > 9) & (e > e.max() - 26))
    out, last = [], -1e9
    for i in rise:
        t = i / 100
        if t - last < gap or any(a <= t <= b or a <= t + 0.2 <= b for a, b in avoid):
            continue
        last = t
        later = rise[rise > i + gap * 100]
        end = min(i + int(longest * 100), len(e), later[0] if len(later) else len(e))
        top = e[i : i + 15].max()
        quiet = np.flatnonzero(e[i + 5 : end] < top + tail)
        if len(quiet):
            end = i + 5 + quiet[0]
        cut = x[max((i - 1) * n, 0) : end * n]
        if len(cut) > 0.08 * SR:
            out.append((top, dsp.fade(cut / np.abs(cut).max(), SR, 0.0005, min(0.05, len(cut) / SR / 3)), t))
    return [(c, t) for _, c, t in sorted(out, key=lambda o: -o[0])]


def cuts(name, longest, count=None, **how):
    clean = how.pop("clean", 1.0)
    found = [c for c, _ in events(tape(name, clean), longest, **how)][:count]
    assert found, f"nothing in {name}"
    return found


def swells(name, count, longest=0.9, avoid=()):
    """Sounds that rise slowly, such as something flying past: cut around their loudest moments."""
    x = tape(name)
    n = SR // 100
    e = np.sqrt((x[: len(x) // n * n].reshape(-1, n) ** 2).mean(axis=1))
    e = np.convolve(e, np.ones(5) / 5, "same")
    for a, b in avoid:
        e[int(a * 100) : int(b * 100)] = 0
    out, half = [], int(longest * 50)
    for _ in range(count):
        i = int(np.argmax(e))
        if e[i] <= 0:
            break
        before, after = np.flatnonzero(e[max(i - half, 0) : i] < e[i] / 14), np.flatnonzero(e[i : i + half] < e[i] / 14)
        a = max(i - half, 0) + before[-1] if len(before) else max(i - half, 0)
        b = i + after[0] if len(after) else min(i + half, len(e))
        cut = dsp.fade(x[a * n : b * n], SR, 0.02, 0.06)
        out.append(cut / np.abs(cut).max())
        e[max(i - half, 0) : i + half] = 0
    return out


def whole(name, longest):
    """A recording of one sound, from where it begins."""
    x = tape(name, 0.5)
    x = x[max(int(np.argmax(np.abs(x) > 0.08)) - 64, 0) :][: int(longest * SR)]
    return [dsp.fade(trimmed(x), SR, 0.002, 0.08)]


def part(name, start, end, clean=1.0):
    x = tape(name, clean)[int(start * SR) : int(end * SR)]
    return x / np.abs(x).max()


def one_of(takes):
    return takes[rng.integers(len(takes))]


def mix(seconds, *layers):
    """Mono: (sound, start in seconds, gain)."""
    out = np.zeros(int(seconds * SR))
    for x, at, gain in layers:
        dsp.add(out, x, at * SR, gain)
    return out


def bent(x, spread=0.06):
    return dsp.pitch(x, 1 + rng.uniform(-spread, spread))


def dull(x, freq):
    return dsp.filt(x, "low", freq, SR)


def trimmed(x, floor=-45):
    loud = np.flatnonzero(np.abs(x).reshape(len(x), -1).max(axis=1) > np.abs(x).max() * 10 ** (floor / 20))
    return x[: loud[-1] + 1]


def write(name, number, x, like=-16.0, peak=0.85):
    """`like` is a loudness in LUFS, or a file to be as loud as. Rare peaks are rounded off."""
    if isinstance(like, str):
        y, sr = sf.read(AUDIO / like)
        like = dsp.loudness(y, sr)
    for _ in range(4):
        x = x * 10 ** ((like - dsp.loudness(x, SR)) / 20)
        knee = peak * 0.7
        over = np.abs(x) > knee
        x[over] = np.sign(x[over]) * (knee + (peak - knee) * np.tanh((np.abs(x[over]) - knee) / (peak - knee)))
    path = AUDIO / f"{name}_{number:02}.ogg"
    path.parent.mkdir(exist_ok=True)
    x = x.astype(np.float32)
    with sf.SoundFile(path, "w", SR, 1 if x.ndim == 1 else 2, format="OGG", subtype="VORBIS", compression_level=0.45) as f:
        for i in range(0, len(x), 8192):
            f.write(x[i : i + 8192])
    print(f"{path.relative_to(AUDIO)}: {len(x) / SR:.2f} s, {dsp.loudness(x, SR):.1f} LUFS, {path.stat().st_size // 1024} KB")


def shot(name, number, x, like=-16.0):
    write(name, number, dsp.fade(trimmed(x), SR, 0.001, 0.04), like)


# --- weapons ---


def clash():
    blades = cuts("Swords Fighting", 1.0, 14) + cuts("Sword, Hits, Scrapes", 1.2, 8) + cuts("R26-26-Sword Fight", 0.9, 8)
    rings = cuts("R27-03-Large Sword Rings", 1.4, 8)
    for i in range(5):
        x = mix(1.8, (bent(blades[i * 2]), 0, 1), (bent(blades[i * 2 + 1]), rng.uniform(0.05, 0.16), 0.55), (bent(rings[i]), 0.0, 0.35))
        shot("combat/katana_clash", i + 2, x, "combat/katana_clash_01.ogg")


def armour():
    hits = cuts("Misc metal hitting metal", 0.7, 10) + cuts("R26-32-Single Sword Hits", 0.8, 8, avoid=[(0, 2.5), (10, 12.5), (19, 22.5)])
    thumps = cuts("R15-20-Padded Hits", 0.4, 6, avoid=[(0, 2.5)])
    for i in range(4):
        x = mix(1.2, (dull(bent(hits[i * 3]), 7000), 0, 0.9), (bent(hits[i * 3 + 1]), 0.03, 0.35), (bent(one_of(thumps)), 0, 0.8))
        shot("combat/katana_armour", i + 2, x, "combat/katana_armour_01.ogg")


def swing():
    swings = swells("R26-27-Sword Whooshes", 6, 0.7, [(0, 2)]) + swells("R26-31-Large Sword Whooshes", 6, 0.7, [(0, 3), (18, 22)])
    for i in range(4):
        shot("combat/katana_swing", i + 2, bent(swings[i * 3]), "combat/katana_swing_01.ogg")


def thrust():
    stabs = cuts("R26-30-Sword Stabs", 0.6, 10, avoid=[(0, 3)])
    thumps = cuts("R15-20-Padded Hits", 0.4, 6, avoid=[(0, 2.5)])
    for i in range(4):
        x = mix(1.0, (bent(stabs[i * 2]), 0, 0.7), (bent(thumps[i]), 0.06, 1.0))
        shot("combat/yari_thrust", i + 2, x, "combat/yari_thrust_01.ogg")


def matchlocks():
    """Single shots: black powder, not a modern rifle's crack."""
    shots = whole("Flintlock fire", 1.8) + whole("Flintlock rifle fire", 2.6) + whole("Musket shots", 2.6)
    return shots + [dull(x, 5000) for x in cuts("R12-09-Rifle Shots, Natural Reverb", 2.0, 6)]


def matchlock():
    shots = matchlocks()
    boom = cuts("Bass Drum, Bang, Hit", 0.8, 6)
    for i in range(5):
        x = mix(2.8, (bent(shots[i], 0.04), 0, 1), (dull(bent(one_of(boom)), 160), 0, 0.5))
        shot("combat/matchlock_fire", i + 2, x, "combat/matchlock_fire_01.ogg")


def volley_of(shots, count, spread):
    """Many shots in a ragged line, stereo; most come early, a few late."""
    out = np.zeros((int(5 * SR), 2))
    for _ in range(count):
        at = rng.gamma(2.2, spread / 3)
        dsp.add(out, dsp.stereo(bent(one_of(shots), 0.12), rng.uniform(-0.8, 0.8)), at * SR, rng.uniform(0.35, 1))
    return out


def volley():
    shots = matchlocks()
    for i, (count, spread) in enumerate([(16, 0.45), (22, 0.7), (28, 0.55)]):
        shot("combat/matchlock_volley", i + 2, volley_of(shots, count, spread), "combat/matchlock_volley_01.ogg")


def matchlock_far():
    """What a kilometre of air and the hills leave of a volley: a roll of thunder."""
    shots = matchlocks()
    rolls = cuts("Distant cannon fire", 3.0, 6)
    for i in range(4):
        x = dsp.filt(volley_of(shots, 14 + 4 * i, 0.5 + 0.12 * i), "low", 750, SR)
        dsp.add(x, dsp.stereo(bent(rolls[i % len(rolls)])), 0, 0.5)
        x = dsp.reverb(x * 0.4, SR, rng, 3.2, 1.0, 900)
        shot("combat/matchlock_far", i + 1, x, -17)


def bow():
    shots = cuts("Shooting arrows from bow", 0.9, 12, gap=0.5)
    for i in range(4):
        shot("combat/yumi_release", i + 2, bent(shots[i], 0.04), "combat/yumi_release_01.ogg")


def arrow_volley():
    shots = cuts("Shooting arrows from bow", 0.9, 12, gap=0.5)
    passes = swells("Five arrows whoosh by", 5)
    for i in range(3):
        out = np.zeros((int(3.5 * SR), 2))
        for _ in range(26 + 6 * i):
            at, pan = rng.gamma(2.2, 0.13), rng.uniform(-0.8, 0.8)
            dsp.add(out, dsp.stereo(bent(one_of(shots), 0.12), pan), at * SR, rng.uniform(0.3, 0.8))
            dsp.add(out, dsp.stereo(bent(one_of(passes), 0.15), -pan), (at + rng.uniform(0.15, 0.6)) * SR, rng.uniform(0.15, 0.5))
        shot("combat/arrow_volley", i + 2, out, "combat/arrow_volley_01.ogg")


def flyby():
    passes = swells("Five arrows whoosh by", 5)
    for i in range(4):
        shot("combat/arrow_flyby", i + 2, bent(passes[i % len(passes)], 0.08), "combat/arrow_flyby_01.ogg")


def arrow_hit():
    hits = cuts("Shooting person with arrow", 0.25, 6, gap=0.5) + whole("into wooden po", 0.4) + whole("into soft wood", 0.4)
    plates = cuts("Misc metal hitting metal", 0.3, 12)
    for i in range(4):
        x = mix(0.9, (bent(hits[-1 - i]), 0, 1), (bent(plates[i + 4]), 0.004, 0.3))
        shot("combat/arrow_armour", i + 2, x, "combat/arrow_armour_01.ogg")


# --- voices ---


def cries():
    """Men in pain, one at a time."""
    speech = [(4.5, 12)]
    out = cuts("R21-09-Man Screams", 1.6, 3, gap=0.9) + cuts("R21-11-Man Screams", 1.6, 3, gap=0.9, avoid=[(0, 1.5)])
    out += cuts("R28-33-Man Long and Short Yells", 1.4, 2, gap=0.9) + cuts("R21-08-Man Moans", 1.3, 2, gap=0.8, avoid=speech)
    out += cuts("R16-09-Men Grunting and Shrieking", 1.1, 5, gap=0.7) + cuts("R15-29-Man Grunting in Pain", 1.0, 3, gap=0.7)
    # Some of what is loud on the tapes is a thump on the microphone.
    voiced = [x for x in out if (dsp.filt(x, "high", 300, SR) ** 2).sum() > 0.4 * (x**2).sum()]
    return [x for x in voiced if len(x) > 0.42 * SR]


def death_cry():
    found = cries()
    order = rng.permutation(len(found))[:8]
    for i, k in enumerate(order):
        x = dsp.pitch(found[k], rng.uniform(0.9, 1.0))
        shot("crowd/death_cry", i + 1, x, -17)


def shouts():
    """Single drawn-out shouts without words, to build a crowd of."""
    out = cuts("R07-58-Excited Men", 1.8, 5, gap=0.8) + cuts("R28-33-Man Long and Short Yells", 1.6, 5, gap=0.8)
    return out + whole("Scream, Angry, Man", 1.6) + whole("Scream, Man 01", 1.5) + whole("Scream, Man 02", 1.6)


def massed(takes, men, spread, seconds, pitch=(0.78, 1.02), far=0.4):
    """A crowd out of a few voices: each is bent, placed, delayed and put at its own distance."""
    out = np.zeros((int(seconds * SR), 2))
    for _ in range(men):
        x = dsp.pitch(one_of(takes), rng.uniform(*pitch))
        depth = rng.random()
        x = dull(x, 1800 + 6000 * (1 - depth))
        at = min(rng.gamma(2, spread / 2), seconds * 0.6)
        dsp.add(out, dsp.stereo(x, rng.uniform(-0.9, 0.9)), at * SR, 1 - 0.7 * depth)
    return dsp.reverb(out / np.sqrt(men), SR, rng, 1.4, far, 2500)[: len(out)]


def war_cry():
    voices = shouts()
    for i, men in enumerate([45, 60, 70, 80]):
        x = massed(voices, men, 0.35 + 0.1 * i, 3.8)
        dsp.add(x, part("Men Cheer and Chant", 1 + 3 * i, 4.5 + 3 * i)[:, None] * [0.5, 0.5], 0, 0.12)
        shot("crowd/war_cry", i + 1, dsp.fade(x, SR, 0.02, 0.9), -15)


def cheer():
    """The end of the army's own victory cheer (oh!), from many throats."""
    own, sr = sf.read(AUDIO / "voices/victory_01.wav")
    own = resample_poly(own, SR, sr)
    for i in range(3):
        voices = [own[int(s * SR) :] / np.abs(own).max() for s in (1.6, 1.9)] + shouts()[:5]
        shot("crowd/cheer", i + 1, dsp.fade(massed(voices, 40 + 15 * i, 0.25 + 0.1 * i, 3.2, (0.82, 1.08)), SR, 0.02, 0.8), -16)


def charge_far():
    """Hooves and a shout from across the field."""
    herd = [part("R14-34-Horses Gallop Steady", 8, 14), part("R14-11-Horses Running By Steady", 8, 14), part("R13-66-Large Group", 6, 12)]
    voices = shouts()
    for i in range(3):
        x = massed(voices, 60, 0.7, 5.5) * 1.2
        dsp.add(x, dsp.stereo(herd[i]), 0.1 * SR, 0.45)
        x = dsp.reverb(dsp.filt(x, "low", 1000, SR), SR, rng, 2.6, 0.9, 1100)
        shot("crowd/charge_far", i + 1, dsp.fade(x[: int(6 * SR)], SR, 0.25, 2.0), -17)


def horses():
    out = cuts("R13-02-Scared Neighs", 1.6, 4, gap=1.0) + cuts("Classic horse whinny", 2.2, 2, gap=1.2)
    return out + cuts("Int horse whinny", 2.4, 2, gap=1.5) + cuts("R12-55-Small Horse Whinnies", 1.8, 2, gap=1.0)


def horse_cry():
    found = [x for x in horses() if len(x) > 0.5 * SR]
    for i in range(5):
        shot("crowd/horse_cry", i + 1, bent(found[i % len(found)], 0.05), -17)


def horse_fall():
    found = [x for x in horses() if len(x) > 0.5 * SR]
    falls = cuts("Body falls on dirt", 0.8, 6, gap=0.4)
    tack = cuts("R12-59-Saddle and Tack", 0.7, 10)
    for i in range(4):
        x = mix(2.6, (bent(found[-1 - i], 0.05)[: int(1.3 * SR)], 0, 0.6))
        dsp.add(x, dsp.pitch(falls[i % len(falls)], 0.75), 0.55 * SR, 1.0)
        dsp.add(x, dsp.pitch(one_of(falls), 0.85), 0.78 * SR, 0.6)
        dsp.add(x, one_of(tack), 0.6 * SR, 0.5)
        shot("crowd/horse_fall", i + 1, x, -16)


# --- loops of many men ---


def write_loop(name, number, x, seconds, like, over=1.5):
    write(name, number, dsp.loop(x, SR, seconds, over), like)


def bed(seconds, layers, copies):
    """Long recordings laid over themselves at odd places and pitches."""
    out = np.zeros((int(seconds * SR), 2))
    for name, (start, end), gain in layers:
        for _ in range(copies):
            x = np.tile(dsp.loop(tape(name, 0.7)[int(start * SR) : int(end * SR)], SR, end - start - 0.6, 0.6), 6)
            x = dsp.pitch(np.roll(x, rng.integers(len(x))), rng.uniform(0.82, 1.0))[: len(out)]
            x = dull(x, rng.uniform(3500, 9000))
            out[: len(x)] += dsp.stereo(x, rng.uniform(-0.9, 0.9)) * gain * rng.uniform(0.6, 1)
    return out / np.sqrt(copies)


def strewn(out, takes, per_second, gain, pitch=0.12):
    """Single sounds all over a loop."""
    for _ in range(int(len(out) / SR * per_second)):
        x = dsp.stereo(bent(one_of(takes), pitch), rng.uniform(-0.9, 0.9))
        dsp.add(out, x, rng.integers(len(out)), gain * rng.uniform(0.2, 1))


def melee_small():
    blades = cuts("Swords Fighting", 0.8, 25) + cuts("R26-26-Sword Fight", 0.8, 15)
    grunts = cuts("R21-12-Two Men Fight Grunts", 0.8, 8, gap=0.5) + cuts("R19-16-Male Grunts", 0.8, 8, gap=0.5) + cuts("R16-09-Men Grunting", 0.9, 8, gap=0.5)
    for i in range(2):
        x = bed(17.5, [("Sword fight clicking with groans", (1, 21), 0.5), ("R21-07-Men Yelling While Fighting", (5, 12), 0.5)], 3)
        strewn(x, blades, 3.0, 0.45)
        strewn(x, grunts, 2.2, 0.8)
        write_loop("crowd/melee_small_loop", i + 1, x, 15 + i, -19)


def melee_large():
    blades = cuts("Swords Fighting", 0.8, 25) + cuts("R26-26-Sword Fight", 0.8, 15)
    voices = shouts() + cries()
    for i in range(2):
        layers = [
            ("Large crowd fighting outdoors with swords", (1, 16), 0.6),
            ("Large crowd fighting indoors with swords", (3, 21), 0.35),
            ("Group of men yelling with sword fight", (1, 22), 0.6),
            ("R26-02-Excited Agitated Crowd", (6, 18), 0.6),
            ("R07-44-Group of Men at a Fight", (3, 40), 0.3),
        ]
        x = bed(20.5, layers, 5)
        strewn(x, [dull(b, 6000) for b in blades], 7.0, 0.22)
        strewn(x, [dull(v, 3500) for v in voices], 5.0, 0.35, 0.2)
        write_loop("crowd/melee_large_loop", i + 1, x, 18 + i, -18)


def panic():
    """Shouting and running: a unit that has had enough."""
    voices = cries() + shouts()
    for i in range(2):
        x = bed(17.5, [("Medium distance panic crowd", (4, 11.5), 0.45), ("Horrified crowd reaction", (5, 12), 0.4)], 4)
        run = tape("R11-24-People Running Heavily", 0.7)[int(1 * SR) : int(11 * SR)]
        for pan in (-0.6, 0.0, 0.6):
            x += dsp.stereo(np.roll(np.tile(dsp.loop(run, SR, 9, 0.8), 2), rng.integers(9 * SR))[: len(x)], pan) * 0.45
        strewn(x, voices, 3.0, 0.5, 0.15)
        write_loop("crowd/panic_loop", i + 1, x, 15 + i, -20)


# --- feet ---

STEP = 0.53
STEPS = 16


def march(steps, men, ragged, extra=()):
    """A company in step, more or less: every foot of every man."""
    n = int(STEPS * STEP * SR)
    out = np.zeros((n, 2))
    for _ in range(men):
        late, pan, depth = rng.normal(0, ragged), rng.uniform(-0.8, 0.8), rng.uniform(0.3, 1)
        for k in range(STEPS):
            x = dsp.stereo(bent(one_of(steps), 0.1), pan)
            dsp.add(out, x, (k * STEP + late + rng.normal(0, 0.02)) * SR % n, depth * rng.uniform(0.6, 1), wrap=True)
    for takes, count, gain in extra:
        for _ in range(count):
            dsp.add(out, dsp.stereo(bent(one_of(takes), 0.1), rng.uniform(-0.7, 0.7)), rng.integers(n), gain * rng.uniform(0.4, 1), wrap=True)
    return out


def feet():
    like = -20
    snow = cuts("Footsteps, Snow, Crunchy", 0.5, 24, gap=0.35) + cuts("R10-35-Footsteps in Deep Snow", 0.6, 24, gap=0.4)
    write("movement/infantry_march_snow_loop", 1, march(snow, 34, 0.07), like)
    boards = [dull(x, 2500) for x in cuts("R10-09-Heavy Boots on Wooden Floor", 0.35, 30, gap=0.25)]
    creaks = [dull(x, 3000) for x in cuts("R17-38-Wood Clattering", 0.5, 8)]
    write("movement/infantry_march_wood_loop", 1, march(boards, 30, 0.06, [(creaks, 7, 1.2)]), like)
    mud = cuts("R25-21-Muddy Footsteps", 0.5, 30, avoid=[(0, 9), (29, 36)], gap=0.3)
    write("movement/infantry_march_mud_loop", 1, march(mud, 26, 0.09), like)


def rattle():
    """Lacquered plates, cords and sword mounts: dry and light, not a knight's."""
    plates = cuts("R12-59-Saddle and Tack", 0.4, 30) + cuts("R17-13-Horse Tack", 0.4, 12) + cuts("R17-14-Jingling Metal", 0.35, 8)
    dry = [dsp.filt(x, "high", 500, SR) for x in plates + cuts("R10-12-Heavy Leather and Wood", 0.4, 12)]
    for i in range(2):
        write("movement/armour_rattle_loop", i + 1, march(dry, 14 + 4 * i, 0.09), -22)


# --- small things ---


def reload():
    """A few men in earshot: the ramrod down the barrel, the pan, the lock."""
    rods = cuts("R27-01-Large Sword Stab and Slide", 0.6, 8, avoid=[(0, 2), (7, 9)])
    locks = cuts("R11-50-Cocking Rifle", 0.4, 12, avoid=[(0, 1)]) + cuts("R28-36-Handling and Rattling Rifle", 0.4, 14, avoid=[(0, 6)])
    for i in range(4):
        x = np.zeros((int(4.5 * SR), 2))
        for man in range(4):
            at, pan, gain = 0.3 * man + rng.uniform(0, 0.6), rng.uniform(-0.6, 0.6), 1 - 0.2 * man
            for sound, wait in [(one_of(locks), 0), (one_of(rods), 0.6), (one_of(rods), 1.1), (one_of(locks), 1.9), (one_of(locks), 2.4)]:
                dsp.add(x, dsp.stereo(bent(sound), pan), (at + wait + rng.uniform(0, 0.25)) * SR, gain * rng.uniform(0.5, 1))
        shot("detail/reload", i + 1, x, -20)


def brace():
    """A hundred shafts come down, and feet are planted."""
    shafts = cuts("R17-38-Wood Clattering", 0.4, 9) + cuts("R10-12-Heavy Leather and Wood", 0.4, 12)
    feet = cuts("R16-16-Small Platoon Marching", 0.35, 16, gap=0.3)
    for i in range(4):
        x = np.zeros((int(2.2 * SR), 2))
        for _ in range(30):
            pan = rng.uniform(-0.9, 0.9)
            dsp.add(x, dsp.stereo(bent(one_of(shafts), 0.15), pan), rng.gamma(3, 0.09) * SR, rng.uniform(0.2, 0.8))
            dsp.add(x, dsp.stereo(bent(one_of(feet), 0.1), pan), (0.35 + rng.gamma(2, 0.05)) * SR, rng.uniform(0.2, 0.8))
        shot("detail/brace", i + 1, x, -18)


def wood_break():
    cracks = cuts("Branch, Snaps, Crackles", 0.5, 5) + cuts("Twig, Small Medium, Breaks", 0.4, 6)
    boards = cuts("Board Hits", 0.6, 10) + cuts("R17-38-Wood Clattering", 0.6, 8)
    falls = [part("Wooden building collapses quickly", 0.4, 2.4), part("R16-01-Structure Falling", 2.6, 4.6), part("R29-04-Crashing Collapse", 4.8, 6.8)]
    for i in range(5):
        x = mix(2.4, (dsp.pitch(cracks[i % len(cracks)], 0.55), 0, 1.0), (dsp.pitch(one_of(cracks), 0.7), 0.09, 0.7))
        dsp.add(x, dsp.pitch(one_of(boards), 0.8), 0.12 * SR, 0.9)
        dsp.add(x, one_of(boards), rng.uniform(0.4, 0.6) * SR, 0.6)
        dsp.add(x, dsp.fade(falls[i % 3], SR, 0.01, 1.0), 0.05 * SR, 0.45)
        shot("detail/wood_break", i + 1, x, -16)


def snort():
    found = cuts("R12-57-Horses Snorting", 1.0, 5, gap=0.8) + cuts("R13-04-Horse Snort", 1.0, 3, gap=0.8)
    for i in range(5):
        shot("detail/horse_snort", i + 1, bent(found[i]), -21)


def banner():
    x = tape("Flag, Large, Flapping")
    for i, start in enumerate([1.4, 12.0, 30.0, 52.0]):
        shot("detail/banner", i + 1, dsp.fade(x[int(start * SR) : int((start + 2.6) * SR)], SR, 0.25, 0.9), -21)


def crow():
    found = cuts("American, Cawing", 1.6, 4, gap=1.0) + cuts("Angry Crows", 1.4, 3, gap=0.9)
    for i in range(5):
        shot("detail/crow", i + 1, bent(found[i], 0.05), -19)


BUILDERS = [clash, armour, swing, thrust, matchlock, volley, matchlock_far, bow, arrow_volley, flyby, arrow_hit]
BUILDERS += [death_cry, war_cry, cheer, charge_far, horse_cry, horse_fall, melee_small, melee_large, panic]
BUILDERS += [feet, rattle, reload, brace, wood_break, snort, banner, crow]

if __name__ == "__main__":
    for build in BUILDERS:
        if not sys.argv[1:] or build.__name__ in sys.argv[1:]:
            rng = np.random.default_rng([1600, sum(map(ord, build.__name__))])
            build()
