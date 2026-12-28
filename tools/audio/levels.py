"""Measures how loud every sound is and suggests its level in the catalogue.

    python tools/audio/levels.py            # a table of all sounds
    python tools/audio/levels.py --check    # fails if a level is off
    python tools/audio/levels.py --write    # puts the suggestions into assets.rs

Recordings differ by 20 dB and more. `level` in crates/game_audio/src/assets.rs
evens that out, so that the code playing a sound only decides how near and how
strong it is. TARGETS says how loud each should be heard next to the others, in
LUFS over its loudest 0.4 s, when played at full strength beside the camera.
The variations of one sound must be alike, or picking another changes its volume.
"""

import re
import sys
from pathlib import Path

import numpy as np
import soundfile as sf

import dsp

ROOT = Path(__file__).resolve().parents[2]
CATALOGUE = ROOT / "crates/game_audio/src/assets.rs"
LINE = re.compile(r"^(    (\w+): (\w+), )([\d.]+)(, \[(.*)\];)$", re.M)

# A sound, or else its whole category. Ambience and music are balanced where they
# are mixed (ambience.rs, build_music.py), so they are only listed.
TARGETS = {
    "KatanaClash": -20.5,
    "KatanaArmour": -20.5,
    "KatanaSwing": -25.0,
    "YariThrust": -23.0,
    "MatchlockShot": -22.5,
    "MatchlockVolley": -19.5,
    "MatchlockFar": -20.0,
    "BowShot": -23.0,
    "ArrowVolley": -20.0,
    "ArrowFlyby": -26.0,
    "ArrowHit": -24.0,
    # Under the blades, or the roar would hide them.
    "MeleeSmall": -25.0,
    "MeleeLarge": -21.5,
    "Panic": -25.0,
    "DeathCry": -23.0,
    "WarCry": -17.5,
    "ChargeFar": -20.0,
    "Cheer": -19.5,
    "HorseCry": -23.0,
    "HorseFall": -21.0,
    "Reload": -27.0,
    "Brace": -24.0,
    "WoodBreak": -19.0,
    "HorseSnort": -28.0,
    "Banner": -30.0,
    "Crow": -24.0,
    "DistantHorn": -20.0,
    # Every ground alike.
    "Marching": -24.0,
    "Rattle": -29.0,
    "Run": -22.0,
    "Hooves": -19.0,
    "Rowing": -26.0,
    "HullCreak": -28.0,
    "HullCrash": -19.0,
    "Cannon": -16.5,
    "Horoku": -18.0,
    "WaterSplash": -24.0,
    "Feedback": -22.5,
    # Dry clicks have high peaks for how loud they are.
    "SelectMatchlocks": -26.0,
    "OrderMove": -25.5,
    "SelectGeneral": -20.0,
    "OrderCharge": -20.0,
    "Horagai": -18.5,
    "Taiko": -20.0,
    "Voice": -15.0,
    "GeneralLost": -12.5,
    "VictoryCheer": -14.0,
}
NEAR_ENOUGH = 1.0  # dB
ALIKE = 3.0


def rounded(level):
    return f"{level:.2f}".rstrip("0") if round(level, 2) != int(round(level, 2)) else f"{level:.1f}"


def main(mode):
    text, wrong = CATALOGUE.read_text(), []

    def visit(line):
        head, name, category, level, tail, files = line.groups()
        files = re.findall(r'"([^"]+)"', files)
        if not files:
            return line[0]
        heard, peak = [], 0
        for f in files:
            x, sr = sf.read(ROOT / "assets/audio" / f)
            heard.append(dsp.loudness(x, sr))
            peak = max(peak, np.abs(x).max())
        loud, spread, now = np.mean(heard), max(heard) - min(heard), float(level)
        target = TARGETS.get(name, TARGETS.get(category))
        suggested = 10 ** ((target - loud) / 20) if target is not None else now
        off = 20 * np.log10(now / suggested)
        note = []
        if abs(off) > NEAR_ENOUGH:
            note.append(f"level is {off:+.1f} dB off")
        if spread > ALIKE and category not in ("Music", "Voice"):
            note.append(f"variations differ by {spread:.1f} dB")
        print(f"{name:16}{category:10}{loud:7.1f} LUFS  x {now:<5} = {loud + 20 * np.log10(now):6.1f}  target {target}  suggested {rounded(suggested):5} peak {peak * now:4.2f}  {'; '.join(note)}")
        wrong.extend(f"{name}: {n}" for n in note)
        return f"{head}{rounded(suggested)}{tail}" if abs(off) > NEAR_ENOUGH else line[0]

    new = LINE.sub(visit, text)
    if mode == "--write":
        CATALOGUE.write_text(new)
    elif mode == "--check" and wrong:
        sys.exit("\n" + "\n".join(wrong))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "")
