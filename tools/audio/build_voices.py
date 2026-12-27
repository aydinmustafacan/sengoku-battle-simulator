"""Speaks the soldiers' Japanese acknowledgements into assets/audio/voices.

    pip install -r tools/audio/requirements.txt
    python tools/audio/build_voices.py MODEL_DIR

MODEL_DIR holds `kokoro-v1.0.onnx` and `voices-v1.0.bin`, from the release
`model-files-v1.0` of https://github.com/thewh1teagle/kokoro-onnx (Kokoro-82M,
Apache 2.0). Each line is several men at once: the Japanese male voice mixed
with others and shifted a little, then driven to sound shouted across a field.
"""

import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from kokoro_onnx import Kokoro

import dsp

SR = 24000
OUT = Path(__file__).resolve().parents[2] / "assets/audio/voices"

# File, line, how it is said (| separates calls), men, speed.
LINES = [
    ("ack_select_01", "はい！", "hai!", 1, 1.0),
    ("ack_select_02", "おう！", "oː!", 3, 1.0),
    ("ack_select_03", "お呼びで！", "ojobide!", 1, 1.0),
    ("ack_move_01", "進め！", "sɯsɯme!", 2, 1.05),
    ("ack_move_02", "承知した！", "ɕoːʨi ɕita!", 1, 1.0),
    ("ack_attack_01", "かかれ！", "kakaɾe!", 3, 1.05),
    ("ack_attack_02", "討ち取れ！", "ɯʨitoɾe!", 2, 0.95),
    ("ack_charge_01", "突撃！", "toʦɯɡeki!", 4, 1.1),
    ("ack_halt_01", "止まれ！", "tomaɾe!", 1, 1.05),
    ("ack_formation_01", "並べ！", "naɾabe!", 1, 1.0),
    ("rally_01", "怯むな！持ちこたえろ！", "çiɾɯmɯna!|moʨikotaeɾo!", 2, 1.0),
    ("general_lost_01", "大将が討たれた！", "taiɕoː ɡa ɯtaɾeta!", 2, 1.15),
    ("enemy_flees_01", "敵が逃げるぞ！", "teki ɡa niɡeɾɯ zo!", 2, 1.15),
    ("victory_01", "えい、えい、おう！", "eːi!|eːi!|oːː!", 6, 0.9),
]
# How much of another voice each man has, and his pitch.
MEN = [("am_fenrir", 0.25, 1.0), ("am_michael", 0.35, 0.94), ("am_onyx", 0.35, 0.9), ("bm_george", 0.3, 1.05), ("am_puck", 0.35, 1.09), ("bm_lewis", 0.3, 0.97)]


def trim(x):
    loud = np.flatnonzero(np.abs(x) > 0.02 * np.abs(x).max())
    return x[max(loud[0] - 200, 0) : loud[-1] + 1500]


def shout(x):
    """More effort: less chest, more of the band the ear is keenest on, and some grit."""
    x = dsp.filt(x, "high", 180, SR)
    x = x + 1.2 * dsp.filt(x, "band", (1200, 3800), SR)
    x = x / np.abs(x).max()
    return np.tanh(2.6 * x)


def main():
    models = Path(sys.argv[1])
    kokoro = Kokoro(str(models / "kokoro-v1.0.onnx"), str(models / "voices-v1.0.bin"))
    rng = np.random.default_rng(1582)
    base = kokoro.get_voice_style("jm_kumo")
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text, phonemes, men, speed in LINES:
        mix = np.zeros((SR * 5, 2))
        end = 0
        for i in range(men):
            other, share, tone = MEN[i]
            style = base * (1 - share) + kokoro.get_voice_style(other) * share
            pace = speed * rng.uniform(0.97, 1.03) / tone
            calls = [trim(kokoro.create(p, voice=style, speed=pace, is_phonemes=True)[0]) for p in phonemes.split("|")]
            x = shout(dsp.pitch(np.concatenate([np.pad(c, (0, SR // 6)) for c in calls]), tone * 1.06))
            at = int(rng.uniform(0, 0.05) * SR) if i else 0
            dsp.add(mix, dsp.stereo(x, 0 if men == 1 else rng.uniform(-0.6, 0.6)), at, 1.0 if i == 0 else 0.7)
            end = max(end, at + len(x))
        x = dsp.reverb(mix[:end], SR, rng, seconds=0.7, wet=0.12, bright=3000)
        x = dsp.fade(dsp.level(x, -20, peak=0.6), SR, end=0.2)
        # One channel: the game places it.
        sf.write(OUT / f"{name}.wav", x.mean(axis=1).astype(np.float32), SR, subtype="PCM_16")
        print(f"{name}: {text} [{phonemes}] {len(x) / SR:.2f} s")


main()
