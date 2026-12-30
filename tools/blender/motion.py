"""How soldiers and horses move: clips as functions of time, solved to bone matrices.

A pose says where the hips, feet and weapon are; hands follow the weapon and
the limbs are bent to fit. All in Blender's axes: x right, y forward, z up.
"""
import math

import numpy as np

from soldiers import bow_points
from shapes import unit, vec
from skeleton import BONES, REST

X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)

# Name, frames, whether it repeats. The order is `Clip` in soldier_model.rs.
CLIPS = [
    ("stand", 40, True),
    ("guard", 32, True),
    ("walk", 32, True),
    ("run", 24, True),
    ("attack", 20, False),
    ("attack_b", 20, False),
    ("attack_c", 20, False),
    ("parry", 20, False),
    ("hit", 14, False),
    ("shoot", 16, False),
    ("reload", 72, False),
    ("rout", 24, True),
    ("cheer", 32, True),
    ("fidget_a", 40, False),
    ("fidget_b", 40, False),
    ("parry_b", 20, False),
    ("dodge", 20, False),
    ("knockdown", 40, False),
    ("climb", 32, True),
    ("haul", 24, False),
    ("fall", 20, True),
    # At sea: at an oar, afloat, and on the way down from a deck.
    ("row", 32, True),
    ("swim", 32, True),
    ("tumble", 20, True),
    # The game knows by the order that everything from here on is a death.
    ("death_back", 32, False),
    ("death_front", 32, False),
    ("death_side", 32, False),
    ("death_knees", 36, False),
    ("death_flung", 36, False),
    ("death_spin", 34, False),
    ("death_slump", 36, False),
]
# Riders neither climb nor haul: their horses' other gaits take those places.
MOUNTED_CLIPS = {"climb": ("trot", 28, True), "haul": ("canter", 28, True)}
ATTACKS = ("attack", "attack_b", "attack_c")
DEATHS = ("death_back", "death_front", "death_side", "death_knees", "death_flung", "death_spin", "death_slump")
# Metres covered by one turn of the clip.
STRIDE = {"walk": 1.15, "run": 2.3, "rout": 2.3}
HORSE_STRIDE = {"walk": 1.7, "trot": 2.5, "canter": 3.5, "run": 4.5, "rout": 4.5}


def clips(kind):
    """The clips of a kind of soldier, in the order of `CLIPS`."""
    return [MOUNTED_CLIPS.get(c[0], c) if kind.startswith("cav_") else c for c in CLIPS]


def stride(kind, clip):
    return (HORSE_STRIDE if kind.startswith("cav_") else {**STRIDE, "climb": CLIMB}).get(clip, 0.0)


def rot(axis, a):
    c, s = math.cos(a), math.sin(a)
    x, y, z = axis
    return np.array([
        [c + x * x * (1 - c), x * y * (1 - c) - z * s, x * z * (1 - c) + y * s],
        [y * x * (1 - c) + z * s, c + y * y * (1 - c), y * z * (1 - c) - x * s],
        [z * x * (1 - c) - y * s, z * y * (1 - c) + x * s, c + z * z * (1 - c)],
    ])


def euler(r):
    """(lean forward, lean right, turn left)"""
    return rot(Z, r[2]) @ rot(Y, r[1]) @ rot(X, -r[0])


def frame(main, side):
    """Rotation whose z axis is `main` and whose y axis is near `side`."""
    z = unit(main)
    y = unit(side - z * np.dot(side, z))
    return np.column_stack([np.cross(y, z), y, z])


def smooth(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


LEGS = ("fl", "fr", "bl", "br")


# --- Poses -----------------------------------------------------------------

def base():
    return {
        "hip": vec(0, 0, 0.90), "hip_rot": vec(0, 0, 0), "spine_rot": vec(0, 0, 0), "chest_rot": vec(0, 0, 0), "head_rot": vec(0, 0, 0),
        "foot_r": vec(0.105, -0.01, 0.085), "foot_l": vec(-0.105, 0.01, 0.085),
        "foot_r_rot": vec(0, 0, -0.2), "foot_l_rot": vec(0, 0, 0.2),  # toes up, -, turn left
        # Hands: free positions, and how far (0..1) each is on the weapon and where along it.
        "free_r": vec(0.29, 0.06, 0.87), "free_l": vec(-0.29, 0.06, 0.87),
        "grip_r": 0.0, "grip_l": 0.0, "along_r": 1.1, "along_l": 1.5,
        "elbow_r": vec(0.5, -1, -0.3), "elbow_l": vec(-0.5, -1, -0.3),
        "knee_r": vec(0.18, 1, 0), "knee_l": vec(-0.18, 1, 0),
        "at": vec(0.3, 0.17, 0), "dir": vec(0, 0, 1), "top": vec(0, 1, 0),  # weapon: origin, axis, front
        "flag_rot": vec(0, 0, 0),
        "prop": 0.0, "ram": 0.5, "string": 0.0, "blade": 0.0, "blade_dir": vec(0, 0.5, 1),
        # The horse: its body's shift and turn, and how much the rider shares them.
        "h_at": vec(0, 0, 0), "h_rot": vec(0, 0, 0), "seat": 0.0,
        "h_neck": vec(0, 0, 0), "h_head": vec(0, 0, 0), "h_tail": vec(0, 0, 0), "h_tail2": vec(0, 0, 0), "h_tail3": vec(0, 0, 0),
        **{f"h_{leg}": REST[f"h_{leg}3"] for leg in LEGS}, **{f"h_{leg}_toe": 0.0 for leg in LEGS},
    }


def pose(start, **changes):
    return {**start, **{k: np.asarray(v, float) if isinstance(v, (tuple, list, np.ndarray)) else float(v) for k, v in changes.items()}}


def mix(a, b, t):
    return {k: a[k] + (b[k] - a[k]) * t for k in a}


def keys(t, *frames):
    """Eases from pose to pose; `frames` are (time, pose)."""
    if t <= frames[0][0]:
        return frames[0][1]
    for (t0, a), (t1, b) in zip(frames, frames[1:]):
        if t <= t1:
            return mix(a, b, smooth((t - t0) / (t1 - t0)))
    return frames[-1][1]


def add(p, **changes):
    return {**p, **{k: p[k] + np.asarray(v, float) for k, v in changes.items()}}


def holds(kind):
    """The weapon at rest, on the march, and ready to fight."""
    b = base()
    if kind == "yari":
        up = pose(b, at=(0.30, 0.20, 0.0), dir=(0.0, -0.015, 1), grip_r=1, along_r=1.13, elbow_r=(0.8, -1, -0.4))
        march = pose(up, at=(0.27, 0.22, 0.24), dir=(0.02, -0.14, 1), along_r=0.90)
        level = pose(b, at=(0.21, -1.12, 0.95), dir=(-0.055, 1, 0.035), grip_r=1, grip_l=1, along_r=0.92, along_l=1.46,
                     hip_rot=(0.04, 0, -0.45), spine_rot=(0.05, 0, -0.12), chest_rot=(0.06, 0, -0.12), head_rot=(0.0, 0, 0.6),
                     elbow_r=(1, -0.8, -0.2), elbow_l=(-0.8, 0.1, -1))
        return up, march, level
    if kind == "yumi":
        up = pose(b, at=(-0.30, 0.13, 0.80), dir=(0.0, 0.10, 1), top=(0, 1, -0.1), grip_l=1, along_l=0, elbow_l=(-0.8, -1, -0.3))
        march = pose(up, at=(-0.31, 0.12, 0.84), dir=(0.05, 0.55, 1), top=(0, 1, -0.5))
        level = pose(up, at=(-0.30, 0.26, 0.95), dir=(0.25, 0.25, 1), blade=1, free_r=(0.26, 0.28, 1.08), blade_dir=(-0.2, 0.75, 0.8),
                     hip_rot=(0.05, 0, 0.35), chest_rot=(0.05, 0, 0.12), head_rot=(0, 0, -0.45), elbow_r=(1, -0.6, -0.5))
        return up, march, level
    if kind == "katana":
        # Resting on the right shoulder; both hands on it to fight.
        up = pose(b, at=(0.235, 0.20, 1.13), dir=(-0.05, -0.62, 0.80), top=(0, -0.8, -0.62), grip_r=1, along_r=-0.07, elbow_r=(0.8, -1, -0.5))
        level = pose(b, at=(0.03, 0.43, 1.06), dir=(-0.05, 0.62, 0.78), top=(0, -0.78, 0.62), grip_r=1, grip_l=1, along_r=-0.06, along_l=-0.18,
                     hip_rot=(0.05, 0, 0.18), spine_rot=(0.05, 0, 0), chest_rot=(0.06, 0, 0), head_rot=(-0.04, 0, -0.18), elbow_r=(1, -0.5, -0.8), elbow_l=(-1, -0.5, -0.8))
        return up, up, level
    if kind == "naginata":
        up = pose(b, at=(0.31, 0.20, 0.0), dir=(0.0, -0.015, 1), grip_r=1, along_r=1.13, elbow_r=(0.8, -1, -0.4))
        march = pose(up, at=(0.26, 0.24, 0.26), dir=(0.03, -0.24, 1), along_r=0.86)
        level = pose(b, at=(0.24, -0.36, 0.86), dir=(-0.16, 1, 0.34), top=(0, 0.3, -1), grip_r=1, grip_l=1, along_r=0.40, along_l=0.95,
                     hip_rot=(0.05, 0, -0.45), spine_rot=(0.05, 0, -0.12), chest_rot=(0.06, 0, -0.12), head_rot=(0, 0, 0.6), elbow_r=(1, -0.8, -0.2), elbow_l=(-0.8, 0.1, -1))
        return up, march, level
    # Muzzle up against the right shoulder; both hands on it when marching.
    up = pose(b, at=(0.20, 0.13, 0.93), dir=(0.10, -0.16, 1), top=(0, -1, -0.2), grip_r=1, along_r=-0.06, elbow_r=(0.7, -1, -0.5))
    march = pose(up, at=(0.17, 0.17, 0.98), dir=(-0.42, 0.10, 1), top=(0, 1, 0), grip_l=1, along_l=0.36, elbow_l=(-1, -0.3, -0.6))
    level = pose(b, at=(-0.26, 0.20, 0.90), dir=(0.1, 0.9, 0.55), grip_l=1, along_l=0.20, blade=1, free_r=(0.26, 0.28, 1.08), blade_dir=(-0.2, 0.75, 0.8),
                 hip_rot=(0.05, 0, 0.35), chest_rot=(0.05, 0, 0.12), head_rot=(0, 0, -0.45), elbow_r=(1, -0.6, -0.5))
    return up, march, level


def staggered(p, lead_left=True):
    """Knees bent, one foot forward."""
    s = 1 if lead_left else -1
    return pose(p, hip=(0, 0.02, 0.835), foot_l=(-0.13, 0.20 * s, 0.085), foot_r=(0.15, -0.22 * s, 0.09), foot_l_rot=(0, 0, 0.1), foot_r_rot=(-0.05, 0, -0.55))


def step(phase, a, duty, lift, center, roll):
    """Ankle (y, z) and toe angle of one foot through a stride."""
    phase %= 1.0
    if phase < duty:
        t = phase / duty
        up = smooth((t - 0.55) / 0.45)
        return center + a * (1 - 2 * t), 0.085 + roll * 0.11 * up, 0.22 * (1 - smooth(t / 0.2)) - 0.62 * roll * up
    t = (phase - duty) / (1 - duty)
    s = smooth(t)
    return center + a * (2 * s - 1), 0.085 + roll * 0.11 * (1 - s) + lift * math.sin(math.pi * min(t * 1.08, 1)) ** 0.9, -0.62 * roll * (1 - s) - 0.35 * roll * math.sin(math.pi * t) + 0.22 * s


def striding(p, t, clip, arms_free):
    run = clip == "run"
    duty, lift, center, roll, hip, bob = (0.36, 0.26, -0.10, 1.35, 0.855, 0.030) if run else (0.58, 0.075, 0.0, 0.9, 0.862, 0.014)
    a = STRIDE[clip] * duty / 2
    ry, rz, rp = step(t, a, duty, lift, center, roll)
    ly, lz, lp = step(t + 0.5, a, duty, lift, center, roll)
    swing = math.sin(math.tau * (t + 0.06))  # +1: right leg forward
    beat = math.cos(math.tau * 2 * (t - (0.10 if run else 0.04)))
    lean = 0.20 if run else 0.05
    q = pose(p, foot_r=(0.085, ry, rz), foot_l=(-0.085, ly, lz), foot_r_rot=(rp, 0, -0.08), foot_l_rot=(lp, 0, 0.08), hip=(0, 0, hip - bob * beat))
    q = add(q, hip_rot=(lean, 0, swing * 0.10), spine_rot=(lean * 0.4, 0, -swing * 0.10), chest_rot=(lean * 0.2, 0, -swing * 0.10), head_rot=(-lean * 1.3, 0, swing * 0.08),
            flag_rot=(-0.05 - 0.10 * run + 0.03 * beat, 0.03 * swing, 0))
    # The weapon rides with the body.
    bounce = -bob * beat
    q = add(q, at=(0, lean * 0.45 + 0.02 * swing, bounce))
    reach = 0.30 if run else 0.19
    for side, s in (("r", 1), ("l", -1)):
        if side in arms_free:
            f = -s * swing
            q["free_" + side] = vec(s * (0.27 - 0.03 * run), 0.10 * run + 0.05 + reach * f, 0.88 + bounce + (0.17 if run else 0.03) + 0.08 * max(f, 0))
    return q


def clip_pose(kind, clip, t):
    if kind.startswith("cav_"):
        # Horses don't climb; their riders need the clips all the same.
        clip = "stand" if clip in ("climb", "haul", "fall") else clip
        return riding(kind.removeprefix("cav_"), clip, t)
    up, march, level = holds(kind)
    tau = math.tau * t
    if clip == "stand":
        b = math.sin(tau)
        sway = math.sin(tau + 1.0)
        return add(up, hip=(0.012 * sway, 0, -0.004 + 0.003 * b), chest_rot=(-0.02 * b, 0, 0), spine_rot=(0.01 * b, -0.012 * sway, 0), head_rot=(0.012 * b, 0, 0.10 * math.sin(tau)),
                   flag_rot=(0.02 * sway, 0.02 * b, 0), at=(0, 0, 0.004 * b if kind not in ("yari", "naginata") else 0), free_l=(0, 0, 0.006 * b), free_r=(0, 0, 0.006 * b))
    if clip == "guard":
        b, s = math.sin(tau), math.sin(tau + 1.3)
        return add(staggered(level), hip=(0.01 * s, 0.018 * b, -0.012 * abs(s)), chest_rot=(0.025 * b, 0, 0), at=(0.012 * s, 0.05 * b, 0.018 * s), dir=(0.01 * b, 0, 0.012 * s),
                   free_r=(0.01 * s, 0.03 * b, 0.02 * s), blade_dir=(0.05 * s, 0.05 * b, 0), flag_rot=(0.03 * b, 0.02 * s, 0))
    if clip == "walk":
        return striding(march, t, clip, {"yumi": "r", "teppo": ""}.get(kind, "l"))
    if clip == "run":
        hold = pose(level, hip_rot=level["hip_rot"] * 0.45, spine_rot=level["spine_rot"], head_rot=level["head_rot"] * 0.6) if kind in ("yari", "naginata") else march
        return striding(hold, t, clip, {"yumi": "r", "katana": "l"}.get(kind, ""))
    if clip in ("climb", "haul"):
        return carried(climbing(kind, clip, t))
    if clip == "fall":
        return carried(plunging(kind, t))
    if clip == "rout":
        return fleeing(kind, march, t)
    if clip == "cheer":
        return cheering(kind, up, march, t)
    if clip in ("fidget_a", "fidget_b"):
        return fidgeting(up, clip, t, kind)
    if clip == "parry":
        return parrying(kind, staggered(level), t)
    if clip == "parry_b":
        return blocking(kind, staggered(level), t)
    if clip == "dodge":
        return dodging(staggered(level), t)
    if clip == "knockdown":
        return knocked_down(kind, staggered(level), t)
    if clip in ("row", "swim", "tumble"):
        return seafaring(clip, t)
    if clip in ("attack_b", "attack_c"):
        return other_attack(kind, clip, staggered(level), t)
    if clip == "attack":
        g = staggered(level)
        if kind == "yari":
            # The rear hand drives the shaft; the front foot lunges with it.
            draw = add(g, at=(0.03, -0.30, 0.05), along_l=0.26, hip=(0, -0.07, 0.0), chest_rot=(-0.05, 0, -0.15), head_rot=(0, 0, 0.12))
            hit = add(g, at=(-0.02, 0.52, 0.10), along_l=-0.30, along_r=-0.05, hip=(0, 0.17, -0.05), foot_l=(0, 0.24, 0), hip_rot=(0.10, 0, 0.15), chest_rot=(0.18, 0, 0.30), head_rot=(-0.15, 0, -0.35), flag_rot=(-0.12, 0, 0))
            return keys(t, (0, g), (0.28, draw), (0.48, hit), (0.60, hit), (1, g))
        if kind == "katana":
            # Both hands swing it from above the head.
            draw = add(g, at=(0.03, -0.30, 0.62), hip=(0, -0.05, 0.02), chest_rot=(-0.14, 0, -0.12), head_rot=(0.08, 0, 0.1))
            draw = pose(draw, dir=(0.10, -0.80, 0.45), top=(0, -0.5, -0.85))
            over = pose(g, at=(0.03, 0.36, 1.62), dir=(0.0, 0.45, 0.9), top=(0, -0.9, 0.45))
            hit = add(g, at=(-0.03, 0.14, -0.10), hip=(0, 0.17, -0.06), foot_l=(0, 0.20, 0), hip_rot=(0.12, 0, 0), chest_rot=(0.26, 0, 0.12), head_rot=(-0.20, 0, -0.1), flag_rot=(-0.12, 0, 0))
            hit = pose(hit, dir=(-0.12, 0.98, -0.22), top=(0, 0.2, 1))
            return keys(t, (0, g), (0.28, draw), (0.40, over), (0.50, hit), (0.64, hit), (1, g))
        if kind == "naginata":
            # A sweep from the right shoulder down across the front.
            draw = add(g, at=(0.02, 0.04, 0.10), hip=(0, -0.06, 0.0), chest_rot=(-0.08, 0, -0.30), head_rot=(0, 0, 0.25))
            draw = pose(draw, dir=(0.10, 0.45, 1.0), top=(-0.7, 0.6, 0.1), along_l=0.72)
            hit = add(g, at=(0.02, 0.24, 0.10), hip=(0, 0.16, -0.06), foot_l=(0, 0.22, 0), hip_rot=(0.10, 0, 0.2), chest_rot=(0.20, 0, 0.30), head_rot=(-0.15, 0, -0.4), flag_rot=(-0.12, 0, 0))
            hit = pose(hit, dir=(-0.42, 0.95, -0.12), top=(-1, -0.5, -0.2), along_l=0.80)
            return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.64, hit), (1, g))
        # A cut from above the shoulder down to the left.
        draw = add(g, free_r=(0.02, -0.26, 0.42), blade_dir=(0.3, -1.3, 0.35), hip=(0, -0.05, 0.01), chest_rot=(-0.12, 0, -0.35), head_rot=(0.05, 0, 0.3))
        hit = add(g, free_r=(-0.22, 0.22, -0.10), blade_dir=(-0.35, 0.35, -0.95), hip=(0, 0.13, -0.05), foot_l=(0, 0.16, 0), hip_rot=(0.12, 0, 0.1), chest_rot=(0.22, 0, 0.35), head_rot=(-0.15, 0, -0.35), flag_rot=(-0.12, 0, 0))
        return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.62, hit), (1, g))
    if clip == "hit":
        g = staggered(level)
        reel = add(g, hip=(0.02, -0.12, -0.04), hip_rot=(-0.12, 0.05, 0.12), chest_rot=(-0.22, 0.10, 0.22), head_rot=(-0.20, 0.08, -0.1), at=(0.05, -0.16, 0.10), dir=(0.10, 0, 0.14),
                   free_r=(0.08, -0.14, 0.10), foot_r=(0.03, -0.12, 0), flag_rot=(0.18, 0, 0))
        return keys(t, (0, g), (0.30, reel), (1, g))
    if clip in ("shoot", "reload"):
        return {"yumi": archer, "teppo": gunner}.get(kind, lambda *_: staggered(level))(clip, t, up)
    return dying(kind, clip, t, up if kind in ("yumi", "teppo") else staggered(level))


# Metres a man rises in one turn of the clip.
CLIMB = 0.9


def slung(kind):
    """The weapon tied across the back, both hands free."""
    b = base()
    low = {"yari": -0.75, "naginata": -0.35, "yumi": 1.05, "katana": 1.35, "teppo": 0.75}[kind]
    down = kind == "katana"
    return pose(b, at=(0.16, -0.30, low), dir=(-0.16, 0.10, -1 if down else 1), top=(0, -1, 0), grip_r=0, grip_l=0, blade=0, prop=0)


def carried(p):
    """What is slung on the back leans and turns with it."""
    r = euler(p["hip_rot"] + p["spine_rot"] + 0.5 * p["chest_rot"])
    return {**p, "at": p["hip"] + r @ (p["at"] + vec(0, 0.06, 0) - base()["hip"]), "dir": r @ p["dir"], "top": r @ p["top"]}


def climbing(kind, clip, t):
    """Up a steep wall or a ladder: hand over hand, the opposite foot pushing."""
    g = pose(slung(kind), hip=(0, 0.02, 0.86), hip_rot=(0.30, 0, 0), spine_rot=(0.08, 0, 0), chest_rot=(0.05, 0, 0), head_rot=(-0.55, 0, 0),
             knee_r=(0.75, 1, 0.1), knee_l=(-0.75, 1, 0.1), elbow_r=(1, -0.4, -0.8), elbow_l=(-1, -0.4, -0.8))
    def limbs(t):
        q = {}
        for side, s, shift in (("r", 1, 0.0), ("l", -1, 0.5)):
            # A limb hangs on while the body rises past it, then reaches up.
            def reach(phase):
                phase %= 1.0
                return 1 - phase / 0.68 if phase < 0.68 else smooth((phase - 0.68) / 0.32)
            hand, foot = reach(t + shift), reach(t + shift + 0.5)
            out = lambda phase: 0.07 * math.sin(math.pi * max((phase % 1.0) - 0.68, 0) / 0.32)
            q["free_" + side] = vec(s * 0.23, 0.42 + 0.28 * hand - out(t + shift), 1.30 + 0.48 * hand)
            q["foot_" + side] = vec(s * 0.16, 0.10 + 0.22 * foot - out(t + shift + 0.5), 0.10 + 0.42 * foot)
            q[f"foot_{side}_rot"] = vec(0.35, 0, -s * 0.35)
        return q
    beat = math.sin(math.tau * t)
    if clip == "climb":
        return add(pose(g, **limbs(t)), hip=(0.035 * beat, 0, 0), hip_rot=(0, 0.06 * beat, 0.08 * beat), chest_rot=(0, 0.05 * beat, -0.10 * beat), head_rot=(0, 0, 0.12 * beat), flag_rot=(0, 0.05 * beat, 0))
    # Over the top: the chest first, then a knee, then up.
    hang = pose(g, **limbs(0.0))
    over = pose(g, hip=(0, 0.20, 0.72), hip_rot=(0.95, 0, 0), chest_rot=(0.15, 0, 0), head_rot=(-0.7, 0, 0), free_r=(0.27, 0.72, 0.62), free_l=(-0.27, 0.70, 0.62),
                foot_r=(0.24, 0.10, 0.42), foot_l=(-0.13, -0.30, 0.12), foot_l_rot=(-0.7, 0, 0.2))
    knee = pose(g, hip=(0, 0.12, 0.55), hip_rot=(0.45, 0, 0), chest_rot=(0.10, 0, 0), head_rot=(-0.4, 0, 0), free_r=(0.26, 0.40, 0.55), free_l=(-0.28, 0.36, 0.50),
                foot_r=(0.15, 0.24, 0.085), foot_l=(-0.13, -0.36, 0.12), foot_l_rot=(-1.0, 0, 0.1))
    up = pose(slung(kind), hip=(0, 0.02, 0.86), hip_rot=(0.12, 0, 0))
    return keys(t, (0, hang), (0.35, over), (0.68, knee), (1, up))


def plunging(kind, t):
    """Backwards off a wall, arms and legs beating the air."""
    a, b = math.sin(math.tau * t), math.cos(math.tau * t)
    return pose(slung(kind), hip=(0, -0.10, 0.80), hip_rot=(-0.95, 0.10 * a, 0), spine_rot=(-0.10, 0, 0), chest_rot=(-0.12, 0, 0.15 * a), head_rot=(0.35, 0, 0.2 * b),
                free_r=(0.52, 0.02 + 0.25 * a, 1.42 + 0.20 * b), free_l=(-0.52, 0.02 - 0.25 * a, 1.42 - 0.20 * b),
                foot_r=(0.17, 0.42 + 0.20 * a, 0.50 + 0.16 * b), foot_l=(-0.17, 0.42 - 0.20 * a, 0.50 - 0.16 * b), flag_rot=(0.3, 0.1 * a, 0))


def lunge(g, ahead=0.16, low=0.05, twist=0.30, lean=0.20, **more):
    """The body that goes with a blow: weight on the front foot, chest turned into it."""
    return add(g, **{**dict(hip=(0, ahead, -low), foot_l=(0, ahead * 1.3, 0), hip_rot=(0.10, 0, 0.15), chest_rot=(lean, 0, twist), head_rot=(-lean * 0.8, 0, -twist), flag_rot=(-0.12, 0, 0)), **more})


def other_attack(kind, clip, g, t):
    """Two more ways to strike, so that a melee isn't a drill."""
    b = clip == "attack_b"
    if kind == "yari":
        if b:
            # Beat down: the shaft is lifted and brought down on heads.
            draw = pose(add(g, at=(0, -0.02, 0.10), hip=(0, -0.05, 0.02), chest_rot=(-0.14, 0, -0.10), head_rot=(0.05, 0, 0.1)), dir=(-0.05, 1, 0.42))
            hit = pose(lunge(g, 0.12, 0.07, 0.12, 0.26, at=(0, 0.18, 0.02)), dir=(-0.06, 1, -0.10))
        else:
            # A low thrust at the legs.
            draw = add(g, at=(0.02, -0.26, 0.12), dir=(0, 0, -0.10), along_l=0.22, hip=(0, -0.06, -0.03), chest_rot=(0.02, 0, -0.12), head_rot=(0, 0, 0.12))
            hit = lunge(g, 0.18, 0.12, 0.26, 0.26, at=(-0.02, 0.46, 0.08), dir=(0, 0, -0.17), along_l=-0.26)
        return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.62, hit), (1, g))
    if kind == "katana":
        if b:
            # A level cut from the left hip across to the right.
            draw = pose(add(g, at=(-0.16, -0.20, -0.02), hip=(0, -0.05, -0.01), chest_rot=(0, 0, 0.35), head_rot=(0, 0, -0.3)), dir=(-0.75, -0.55, 0.25), top=(-0.3, 0.5, 0.2))
            mid = pose(lunge(g, 0.10, 0.04, 0, 0.12, at=(0.0, 0.12, 0.02)), dir=(-0.35, 0.92, 0.10), top=(0.9, 0.3, 0.1))
            hit = pose(lunge(g, 0.16, 0.06, -0.40, 0.14, at=(0.14, 0.02, 0.0)), dir=(0.75, 0.62, 0.05), top=(0.6, -0.7, 0.1))
            return keys(t, (0, g), (0.28, draw), (0.42, mid), (0.52, hit), (0.64, hit), (1, g))
        # A thrust from the chest.
        draw = pose(add(g, at=(0.06, -0.20, 0.06), hip=(0, -0.05, 0), chest_rot=(-0.04, 0, -0.2), head_rot=(0, 0, 0.2)), dir=(-0.05, 0.98, 0.12), top=(-0.8, 0, 0.6))
        hit = pose(lunge(g, 0.20, 0.07, 0.18, 0.16, at=(-0.04, 0.18, 0.16)), dir=(-0.02, 1, 0.05), top=(-0.8, 0, 0.6))
        return keys(t, (0, g), (0.30, draw), (0.48, hit), (0.58, hit), (1, g))
    if kind == "naginata":
        if b:
            # An upward cut from beside the right knee.
            draw = pose(add(g, at=(0.04, -0.06, 0.12), hip=(0, -0.05, -0.05), chest_rot=(0.10, 0, -0.25), head_rot=(-0.05, 0, 0.2)), dir=(0.16, 0.92, -0.38), top=(0, 0.5, 0.9), along_l=0.70)
            hit = pose(lunge(g, 0.14, 0.02, 0.25, 0.02, at=(0.0, 0.20, 0.10)), dir=(-0.18, 0.92, 0.45), top=(0, -0.5, 0.9), along_l=0.74)
        else:
            draw = pose(add(g, at=(0.02, -0.24, 0.05), hip=(0, -0.06, 0), chest_rot=(-0.05, 0, -0.2), head_rot=(0, 0, 0.15)), along_l=0.80)
            hit = pose(lunge(g, 0.18, 0.06, 0.28, 0.18, at=(-0.02, 0.38, 0.14)), dir=(-0.14, 1, 0.12), along_l=0.72)
        return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.62, hit), (1, g))
    # Archers and gunners, with the sword in their right hand.
    if b:
        draw = pose(add(g, free_r=(-0.34, -0.06, 0.10), hip=(0, -0.04, 0), chest_rot=(0, 0, 0.3), head_rot=(0, 0, -0.25)), blade_dir=(-1, -0.2, 0.35))
        hit = pose(lunge(g, 0.14, 0.05, -0.25, 0.14, free_r=(0.12, 0.18, 0.02)), blade_dir=(0.75, 0.65, 0.05))
    else:
        draw = pose(add(g, free_r=(0.04, -0.28, 0.0), hip=(0, -0.05, 0), chest_rot=(-0.04, 0, -0.3), head_rot=(0, 0, 0.25)), blade_dir=(-0.1, 1, 0.1))
        hit = pose(lunge(g, 0.18, 0.06, 0.30, 0.16, free_r=(-0.12, 0.30, 0.16)), blade_dir=(-0.05, 1, 0.0))
    return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.62, hit), (1, g))


def parrying(kind, g, t):
    """The weapon across the body, and the weight thrown back."""
    back = dict(hip=(0, -0.10, -0.03), hip_rot=(-0.06, 0, 0), chest_rot=(-0.12, 0, 0.15), head_rot=(0.05, 0, -0.12), foot_r=(0.02, -0.08, 0), flag_rot=(0.10, 0, 0))
    if kind == "yari":
        up = pose(add(g, **back, at=(0.05, -0.06, 0.14)), dir=(-0.34, 0.92, 0.24))
    elif kind == "naginata":
        up = pose(add(g, **back, at=(0.02, -0.02, 0.08)), dir=(-0.55, 0.62, 0.75), top=(0, 0.8, -0.4))
    elif kind == "katana":
        up = pose(add(g, **back, at=(0.05, -0.08, 0.20)), dir=(-0.80, 0.25, 0.42), top=(0.2, -0.6, 0.8))
    else:
        up = pose(add(g, **back, free_r=(-0.02, -0.02, 0.32)), blade_dir=(-0.95, 0.25, 0.25))
    return met(t, g, up, add(up, at=(0.05, -0.07, -0.03), free_r=(0.05, -0.07, -0.03), hip=(0, -0.05, -0.02), chest_rot=(-0.06, 0, 0.06)), add(up, at=(-0.05, 0.10, 0.02), free_r=(-0.05, 0.10, 0.02), hip=(0, 0.06, 0)))


def met(t, g, up, jolt, shove):
    """A defence that meets a blow. The game runs it on the attacker's clock,
    and every blow lands half way through."""
    return keys(t, (0, g), (0.10, g), (0.38, up), (0.48, up), (0.55, jolt), (0.74, shove), (1, g))


def blocking(kind, g, t):
    """The weapon held up level against a blow from above."""
    low = dict(hip=(0, -0.02, -0.10), chest_rot=(-0.10, 0, 0.12), head_rot=(-0.10, 0, -0.05), foot_r=(0.03, -0.06, 0), flag_rot=(0.06, 0, 0))
    if kind == "yari":
        up = pose(add(g, **low), at=(1.17, 0.02, 1.50), dir=(-1, 0.20, 0.10), top=(0, 0.3, 1))
    elif kind == "naginata":
        up = pose(add(g, **low), at=(0.68, 0.14, 1.52), dir=(-1, 0.16, 0.12), top=(0, 0.3, 1))
    elif kind == "katana":
        up = pose(add(g, **low), at=(-0.02, 0.36, 1.46), dir=(-0.95, 0.30, 0.10), top=(0, 0.2, 1))
    else:
        up = pose(add(g, **low), free_r=(0.24, 0.28, 1.60), blade_dir=(-0.95, 0.25, 0.05))
    return met(t, g, up, add(up, at=(0, -0.03, -0.12), free_r=(0, -0.03, -0.12), hip=(0, -0.02, -0.07)), add(up, at=(0, 0.10, 0.04), free_r=(0, 0.10, 0.04), hip=(0, 0.04, 0.03)))


def dodging(g, t):
    """A quick step back, out of reach."""
    lift = add(g, hip=(0.05, -0.16, 0.01), hip_rot=(-0.08, 0.03, 0.10), chest_rot=(0.05, 0, 0.15), foot_l=(0, -0.10, 0.10), at=(0.04, -0.16, 0.03), free_r=(0.04, -0.14, 0.02), free_l=(0, -0.12, 0.02), head_rot=(0.03, 0, -0.1))
    away = add(g, hip=(0.09, -0.38, -0.08), hip_rot=(-0.02, 0.05, 0.18), chest_rot=(0.16, 0, 0.22), foot_l=(0.02, -0.30, 0), foot_r=(0.06, -0.38, 0), at=(0.09, -0.38, -0.02), free_r=(0.08, -0.36, -0.04), free_l=(0.06, -0.34, 0), head_rot=(-0.08, 0, -0.22), flag_rot=(-0.14, 0, 0))
    back = add(g, hip=(0.03, -0.14, -0.02), foot_l=(0, -0.04, 0.07), foot_r=(0.02, -0.12, 0), at=(0.03, -0.14, 0), free_r=(0.03, -0.12, 0), free_l=(0, -0.12, 0))
    return keys(t, (0, g), (0.06, g), (0.22, lift), (0.42, away), (0.60, away), (0.82, back), (1, g))


def knocked_down(kind, g, t):
    """Bowled over by a horse: down on his back, up on one knee, on his feet."""
    main = "l" if kind in ("yumi", "teppo") else "r"
    x = -1 if main == "l" else 1
    other = "r" if main == "l" else "l"

    def held(p, hand, d):
        """Moves the weapon so that its one hand is at `hand`."""
        d = unit(np.asarray(d, float))
        return pose(p, at=np.asarray(hand, float) - d * p["along_" + main], dir=d, **{"grip_" + other: 0})

    flat_dir = {"yari": (0.10, 1, 0.12), "naginata": (0.12, 1, 0.12), "katana": (0.5, 0.8, 0.15), "yumi": (-0.4, 1, 0.3), "teppo": (-0.3, 1, 0.1)}[kind]
    struck = held(add(g, hip=(0.02, -0.28, -0.22), hip_rot=(-0.55, 0.08, 0), chest_rot=(-0.10, 0, 0.1), head_rot=(0.30, 0, 0), foot_l=(-0.03, 0.10, 0.16), flag_rot=(0.2, 0, 0)), (x * 0.52, -0.10, 0.95), unit(flat_dir) + vec(0, 0, 0.4))
    struck = pose(struck, **{"free_" + other: vec(-x * 0.55, -0.15, 1.05)})
    down = held(pose(struck, hip=(0.04, -0.62, 0.14), hip_rot=(-1.36, 0.06, 0.08), spine_rot=(0.06, 0, 0), chest_rot=(0.10, 0, 0), head_rot=(0.45, 0.1, 0), foot_r=(0.16, 0.02, 0.10), foot_l=(-0.20, 0.10, 0.28),
                     foot_r_rot=(0.3, 0, -0.4), foot_l_rot=(0.8, 0, 0.4), knee_r=(0.4, 0.3, 1), knee_l=(-0.4, 0.2, 1)), (x * 0.58, -0.75, 0.10), flat_dir)
    down = pose(down, **{"free_" + other: vec(-x * 0.55, -0.95, 0.07)})
    sit = held(pose(down, hip=(0.02, -0.46, 0.17), hip_rot=(-0.38, 0.05, 0.05), spine_rot=(0.10, 0, 0), chest_rot=(0.22, 0, 0), head_rot=(0.10, 0, 0), foot_r=(0.16, -0.05, 0.09), foot_l=(-0.18, 0.06, 0.09), foot_l_rot=(0.1, 0, 0.3)), (x * 0.46, -0.38, 0.30), flat_dir)
    sit = pose(sit, **{"free_" + other: vec(-x * 0.36, -0.78, 0.07)})
    knee = held(pose(g, hip=(0.02, -0.12, 0.50), hip_rot=(0.30, 0, 0), chest_rot=(0.18, 0, 0), head_rot=(-0.15, 0, 0), foot_r=(0.13, -0.42, 0.10), foot_r_rot=(-1.1, 0, -0.1), foot_l=(-0.13, 0.14, 0.085)), (x * 0.36, 0.22, 0.62), unit(flat_dir) + vec(0, 0, 0.3))
    knee = pose(knee, **{"free_" + other: vec(-x * 0.14, 0.20, 0.58)})
    return keys(t, (0, g), (0.14, struck), (0.28, down), (0.40, down), (0.62, sit), (0.80, knee), (1, g))


def seafaring(clip, t):
    """Without weapons: those are far below, under the deck or the water."""
    tau = math.tau * t
    s, c = math.sin(tau), math.cos(tau)
    b = pose(base(), at=(0, 0, -1.6), dir=(0, 0, -1))
    if clip == "row":
        # He faces the ship's side and works the oar to and fro in front of him.
        hands = vec(0.21 * s, 0.46 + 0.03 * c, 0.98 + 0.07 * c)
        return pose(b, hip=(0.09 * s, 0.02, 0.84), hip_rot=(0.12, 0.07 * s, -0.12 * s), spine_rot=(0.08, 0.05 * s, -0.10 * s), chest_rot=(0.10, 0, -0.14 * s), head_rot=(-0.12, 0, 0.20 * s),
                    foot_r=(0.24, -0.02, 0.085), foot_l=(-0.24, 0.02, 0.085), free_r=hands + vec(0.07, 0, 0), free_l=hands + vec(-0.07, 0.02, 0.02),
                    elbow_r=(1, -0.5, -0.8), elbow_l=(-1, -0.5, -0.8), flag_rot=(0, 0.08 * s, 0))
    if clip == "swim":
        # The water is at the height of his feet when he stands: only the head,
        # the shoulders and now and then an arm are out of it.
        kick = 0.16 * s
        return pose(b, hip=(0, -0.22, -0.52 + 0.04 * math.sin(2 * tau)), hip_rot=(0.62, 0.10 * s, 0), spine_rot=(0.10, 0, 0.08 * s), chest_rot=(0.02, 0, 0.16 * s), head_rot=(-0.75, 0, -0.18 * s),
                    foot_r=(0.12, -0.72 + kick, -1.10), foot_l=(-0.12, -0.72 - kick, -1.10), foot_r_rot=(-1.0, 0, 0), foot_l_rot=(-1.0, 0, 0),
                    free_r=(0.34, 0.30 + 0.30 * c, -0.10 + 0.26 * s), free_l=(-0.34, 0.30 - 0.30 * c, -0.10 - 0.26 * s), elbow_r=(1, -0.3, 0.3), elbow_l=(-1, -0.3, 0.3))
    return pose(b, hip_rot=(0.30 + 0.12 * s, 0.10 * c, 0), chest_rot=(0.10, 0.10 * s, 0.20 * c), head_rot=(0.15, 0, 0), foot_r=(0.20, 0.22 + 0.16 * s, 0.26 + 0.08 * c), foot_l=(-0.20, -0.18 - 0.16 * s, 0.20 - 0.08 * c),
                free_r=(0.62, 0.18 + 0.22 * c, 1.42 + 0.22 * s), free_l=(-0.62, 0.18 - 0.22 * c, 1.42 - 0.22 * s), elbow_r=(1, 0, -0.3), elbow_l=(-1, 0, -0.3))


def fleeing(kind, march, t):
    """A headlong run: bent forward, arms flailing, a look over the shoulder."""
    p = striding(march, t, "run", {"yumi": "r", "katana": "l"}.get(kind, "l"))
    swing = math.sin(math.tau * (t + 0.06))
    look = max(0.0, math.sin(math.tau * t - 0.8)) ** 2
    p = add(p, hip=(0, 0, -0.02), hip_rot=(0.12, 0.05 * swing, 0), chest_rot=(0.10, 0, 0.12 * swing + 0.30 * look), head_rot=(-0.05, 0, 0.75 * look), flag_rot=(-0.12, 0.10 * swing, 0))
    if kind != "teppo":
        p = add(p, free_l=(-0.05, 0.02, 0.22 + 0.14 * swing))
    return p


def cheering(kind, up, march, t):
    """The weapon pumped at the sky, twice a turn."""
    beat = 0.5 - 0.5 * math.cos(math.tau * 2 * t)
    tau = math.tau * t
    body = dict(hip=(0.012 * math.sin(tau), 0, -0.03 + 0.035 * beat), chest_rot=(-0.10 - 0.06 * beat, 0, -0.10), head_rot=(-0.22, 0, 0.08 * math.sin(tau)), flag_rot=(0.06 * beat, 0.05 * math.sin(tau), 0))
    if kind in ("yari", "naginata"):
        p = add(up, **body, at=(0.0, 0.10, 0.18 + 0.30 * beat))
    elif kind == "katana":
        p = pose(add(up, **body), at=(0.26, 0.20, 1.52 + 0.24 * beat), dir=(0.05, 0.20 * (1 - beat), 1), top=(0, -1, 0.2), elbow_r=(1, -0.3, -0.2))
    elif kind == "yumi":
        p = pose(add(up, **body), free_r=(0.30, 0.16, 1.52 + 0.28 * beat), elbow_r=(1, -0.2, -0.1))
    else:
        p = pose(add(up, **body), at=(0.28, 0.16, 1.34 + 0.24 * beat), dir=(0.10, 0.05, 1), top=(0, -1, 0))
    # The other fist joins in half way through.
    if kind != "yumi":
        p = pose(p, free_l=(-0.30, 0.14, 1.20 + 0.35 * beat), elbow_l=(-1, -0.2, -0.2))
    return p


def fidgeting(up, clip, t, kind):
    if clip == "fidget_a":
        # Shifts his weight and looks along the line.
        a = add(up, hip=(0.045, 0, -0.012), hip_rot=(0, 0.04, 0.10), chest_rot=(0.02, -0.05, 0.08), head_rot=(0, 0, 0.62), foot_l=(0, 0.06, 0), flag_rot=(0, 0.04, 0))
        b = add(up, hip=(-0.040, 0, -0.012), hip_rot=(0, -0.04, -0.08), chest_rot=(0.02, 0.05, -0.10), head_rot=(0.04, 0, -0.60), foot_l=(0, 0.06, 0), flag_rot=(0, -0.04, 0))
        return keys(t, (0, up), (0.20, a), (0.42, a), (0.62, b), (0.82, b), (1, up))
    # Wipes his brow with the hand that is free, and rolls his neck.
    s = "r" if kind == "yumi" else "l"
    x = 1 if s == "r" else -1
    reach = {"free_" + s: vec(x * 0.10, 0.20, 1.50), "elbow_" + s: vec(x, 0.2, -0.6)}
    brow = add(pose(up, **reach), head_rot=(0.22, 0, x * -0.10), chest_rot=(0.05, 0, 0))
    wiped = add(pose(brow, **{"free_" + s: vec(x * 0.20, 0.16, 1.46)}), head_rot=(-0.10, 0, 0))
    roll = add(up, head_rot=(0.10, 0.28, 0), chest_rot=(-0.03, 0, 0))
    return keys(t, (0, up), (0.22, brow), (0.36, wiped), (0.46, brow), (0.66, up), (0.80, roll), (1, up))


def archer(clip, t, up):
    # Side-on, left shoulder towards the enemy.
    turned = pose(up, hip=(0, 0, 0.885), hip_rot=(0, 0, -1.05), spine_rot=(0, 0, -0.18), chest_rot=(0, 0, -0.12), head_rot=(0, 0, 1.25), foot_l=(-0.05, 0.21, 0.085), foot_r=(0.05, -0.21, 0.085),
                  foot_l_rot=(0, 0, -0.55), foot_r_rot=(0, 0, -1.35), knee_l=(0.4, 1, 0), knee_r=(1, 0.4, 0), elbow_l=(-1, 0, -0.8), elbow_r=(1, -0.7, 0.1))
    low = pose(turned, at=(0.06, 0.36, 1.02), dir=(0.45, 0.10, 1), top=(0.1, 1, -0.1))
    hand = lambda p, back, x=0.0, z=0.02: p["at"] - unit(p["top"]) * back + vec(x, 0, z)
    nocked = pose(low, prop=1, string=1)
    nocked["free_r"] = hand(nocked, 0.17)
    quiver = pose(low, free_r=(0.27, -0.16, 1.18))
    fetched = pose(quiver, prop=1)
    raised = pose(turned, at=(0.045, 0.43, 1.62), dir=(0.08, -0.06, 1), top=(0.0, 1, 0.12), prop=1, string=1)
    raised["free_r"] = hand(raised, 0.24)
    full = pose(turned, at=(0.045, 0.52, 1.44), dir=(0.10, -0.14, 1), top=(0.0, 1, 0.14), prop=1, string=1, chest_rot=(-0.05, 0, -0.30))
    full["free_r"] = vec(0.075, -0.135, 1.475)
    if clip == "shoot":
        loose = pose(full, prop=0, string=0, free_r=(0.17, -0.34, 1.46), chest_rot=(-0.07, 0, -0.42))
        after = pose(loose, dir=(0.10, 0.22, 1), top=(0.0, 1, -0.22))
        # The string leaves the hand in one frame.
        return full if t <= 0 else keys(t, (0.0, loose), (0.35, after), (0.6, after), (1, low))
    if t < 0.26:
        return keys(t, (0, low), (0.12, low), (0.24, quiver))
    if t < 0.42:
        near = pose(fetched, free_r=nocked["free_r"])
        return keys(t, (0.26, fetched), (0.42, near))
    return keys(t, (0.42, nocked), (0.74, add(nocked, chest_rot=(0.02, 0, 0))), (0.86, raised), (0.97, full), (1, full))


def gunner(clip, t, up):
    side = pose(up, hip=(0, 0, 0.865), hip_rot=(0.04, 0, -0.75), spine_rot=(0.04, 0, -0.10), chest_rot=(0.05, 0, -0.05), head_rot=(0.12, 0.10, 0.82), foot_l=(-0.10, 0.21, 0.085), foot_r=(0.12, -0.20, 0.085),
                foot_l_rot=(0, 0, -0.2), foot_r_rot=(0, 0, -1.1), knee_r=(0.8, 1, 0))
    # The short stock is held against the cheek, not the shoulder.
    aim = pose(side, at=(0.095, 0.28, 1.485), dir=(-0.02, 1, 0.0), top=(0, 0, 1), grip_r=1, grip_l=1, along_r=-0.05, along_l=0.27, elbow_r=(1, -0.2, -0.35), elbow_l=(-0.2, 0.1, -1))
    port = pose(side, at=(0.13, 0.22, 1.05), dir=(-0.40, 0.35, 1), top=(0, 1, -0.3), grip_r=1, grip_l=1, along_r=-0.05, along_l=0.34, head_rot=(0.25, 0, 0.6), elbow_l=(-1, 0, -0.6))
    if clip == "shoot":
        kick = add(aim, at=(0, -0.09, 0.035), dir=(0, 0, 0.17), hip=(0, -0.035, 0), chest_rot=(-0.10, 0, -0.05), flag_rot=(0.10, 0, 0))
        return keys(t, (0, aim), (0.10, kick), (0.45, aim), (0.65, aim), (1, port))
    # Butt on the ground, muzzle before the chest.
    down = pose(up, hip_rot=(0.05, 0, 0), chest_rot=(0.12, 0, 0), head_rot=(0.28, 0, -0.05), foot_l=(-0.14, 0.10, 0.085), foot_r=(0.14, -0.06, 0.085), at=(-0.03, 0.36, 0.27), dir=(0.03, -0.10, 1), top=(0, 1, 0),
                grip_l=1, along_l=0.74, grip_r=0, elbow_l=(-1, -0.2, -0.2), elbow_r=(1, -0.4, 0.1))
    at = lambda z: down["at"] + unit(down["dir"]) * z
    flask = pose(down, free_r=(0.21, 0.15, 0.98))
    pour = pose(down, free_r=at(1.08) + vec(0.02, -0.02, 0.02))
    out = pose(down, prop=1, ram=0.80, free_r=at(1.32))
    push = pose(out, ram=0.18, free_r=at(1.10))
    prime = pose(port, at=(0.02, 0.27, 1.10), dir=(-0.55, 0.75, 0.42), top=(0, 0, 1), grip_l=1, along_l=0.22, grip_r=0, free_r=(0.09, 0.31, 1.15), head_rot=(0.35, 0, 0.5))
    if t < 0.36:
        return keys(t, (0, port), (0.10, flask), (0.18, flask), (0.25, pour), (0.32, pour), (0.36, out))
    if t < 0.66:
        return keys(t, (0.36, out), (0.42, push), (0.48, out), (0.53, push), (0.58, out), (0.63, push), (0.66, out))
    out = pose(out, prop=0)
    return keys(t, (0.66, out), (0.75, prime), (0.86, prime), (0.95, aim), (1, aim))


def turned(p, a):
    """The pose of a man who has turned left by `a` where he stands."""
    r = rot(Z, a)
    q = {**p, **{k: r @ p[k] for k in ("hip", "foot_r", "foot_l", "free_r", "free_l", "elbow_r", "elbow_l", "knee_r", "knee_l")}}
    return add(q, hip_rot=(0, 0, a), foot_r_rot=(0, 0, a), foot_l_rot=(0, 0, a))


def dying(kind, clip, t, start):
    """The weapon drops beside the body; the hands let go of it at once."""
    s = start
    solved = solve(kind, s)
    s = pose(s, free_r=solved["hand_r"][1], free_l=solved["hand_l"][1], grip_r=0, grip_l=0, prop=0, string=0)
    half = {"yari": 1.95, "naginata": 1.1}.get(kind, 0.35)
    side = 0.46 if kind != "yumi" else -0.48
    if clip == "death_back":
        buckle = pose(s, hip=(0.03, -0.10, 0.70), hip_rot=(-0.10, 0.05, s["hip_rot"][2] * 0.6), chest_rot=(-0.25, 0.1, 0), head_rot=(0.25, 0.1, 0.1), free_r=(0.36, 0.22, 1.05), free_l=(-0.34, 0.20, 1.12),
                      at=s["at"] + vec(0.05, -0.05, -0.25), dir=unit(s["dir"]) + vec(0.35 * np.sign(side), 0, -0.1), flag_rot=(0.1, 0.1, 0))
        falling = pose(buckle, hip=(0.03, -0.50, 0.30), hip_rot=(-0.95, 0.08, 0.05), spine_rot=(0.05, 0, 0), chest_rot=(0.10, 0.05, 0), head_rot=(0.45, 0, 0), free_r=(0.46, -0.50, 0.75), free_l=(-0.44, -0.45, 0.80))
        flat = pose(falling, hip=(0.03, -0.60, 0.125), hip_rot=(-1.52, 0.04, 0.10), spine_rot=(-0.02, 0, 0), chest_rot=(-0.02, 0, 0), head_rot=(0.12, 0.25, 0.0), free_r=(0.58, -0.88, 0.055), free_l=(-0.50, -1.22, 0.055),
                    foot_r=(0.17, 0.10, 0.085), foot_l=(-0.20, 0.17, 0.06), foot_r_rot=(0.15, 0, -0.5), foot_l_rot=(0.7, 0, 0.8), knee_r=(0.8, 0.5, 1), knee_l=(-1, 0.2, 0.7), flag_rot=(0.0, 0.0, 0),
                    elbow_r=(1, 0, 0), elbow_l=(-1, 0, 0), at=(side, -0.55 - half * 0.8, 0.03), dir=(0.10, 1, 0.0), top=(1, 0, 0.1))
        settle = add(flat, hip=(0, 0, 0.02), chest_rot=(0.05, 0, 0), free_r=(0, 0, 0.05), free_l=(0, 0, 0.06))
        return keys(t, (0, s), (0.26, buckle), (0.52, falling), (0.70, flat), (0.80, settle), (0.92, flat), (1, flat))
    if clip == "death_side":
        # Spun round by the blow, he goes down on his right side.
        spin = pose(s, hip=(0.08, -0.04, 0.76), hip_rot=(0.02, 0.22, s["hip_rot"][2] - 0.5), chest_rot=(0.05, 0.25, -0.35), head_rot=(0.1, 0.2, -0.2), free_r=(0.42, 0.10, 0.95), free_l=(-0.10, 0.34, 1.10),
                    at=s["at"] + vec(0.10 * np.sign(side), 0, -0.25), dir=unit(s["dir"]) + vec(0.45 * np.sign(side), 0, -0.1), flag_rot=(0, 0.15, 0))
        falling = pose(spin, hip=(0.30, -0.06, 0.34), hip_rot=(0.05, 1.05, -0.35), spine_rot=(0, 0.05, 0), chest_rot=(0.12, 0.10, -0.10), head_rot=(0.10, -0.15, 0), free_r=(0.80, 0.22, 0.45), free_l=(0.42, 0.42, 0.75), foot_l=(-0.10, 0.10, 0.10))
        flat = pose(falling, hip=(0.40, -0.06, 0.155), hip_rot=(0.12, 1.50, -0.30), spine_rot=(0.10, 0, 0), chest_rot=(0.18, 0, 0), head_rot=(0.18, 0.10, 0), free_r=(0.98, 0.50, 0.06), free_l=(0.88, 0.42, 0.10),
                    foot_r=(-0.28, 0.18, 0.08), foot_l=(-0.36, -0.10, 0.12), foot_r_rot=(-0.4, 0, -1.4), foot_l_rot=(-0.4, 0, -1.4), knee_r=(0.1, 1, 0.1), knee_l=(0.1, 1, 0.3), elbow_r=(0.2, 1, 0), elbow_l=(0, 1, 0.5),
                    at=(side + 0.25, 0.75 - half * 0.8, 0.03), dir=(0.22, 1, 0.0), top=(1, 0, 0.1), flag_rot=(0, 0, 0))
        settle = add(flat, hip=(0, 0, 0.015), free_l=(0, 0, 0.04))
        return keys(t, (0, s), (0.24, spin), (0.52, falling), (0.72, flat), (0.82, settle), (0.94, flat), (1, flat))
    if clip == "death_flung":
        # Thrown through the air by a horse or a heavy ball.
        hit = pose(s, hip=(0.02, -0.40, 0.98), hip_rot=(-0.50, 0.10, s["hip_rot"][2] * 0.5), chest_rot=(0.30, 0.1, 0), head_rot=(0.40, 0, 0), free_r=(0.50, 0.15, 1.35), free_l=(-0.50, 0.20, 1.30), foot_r=(0.16, 0.28, 0.42), foot_l=(-0.18, 0.36, 0.55),
                   at=s["at"] + vec(0.10 * np.sign(side), -0.10, 0.10), dir=unit(s["dir"]) + vec(0.5 * np.sign(side), -0.2, 0.3), flag_rot=(0.2, 0, 0))
        air = pose(hit, hip=(0.04, -1.25, 0.62), hip_rot=(-1.30, 0.16, 0.10), chest_rot=(0.05, 0, 0), head_rot=(0.20, 0, 0), free_r=(0.62, -1.55, 1.05), free_l=(-0.58, -1.60, 0.98), foot_r=(0.24, -0.45, 0.75), foot_l=(-0.22, -0.40, 0.95),
                   at=(side, -0.3 - half * 0.8, 0.5), dir=(0.5, 1, 0.2))
        land = pose(air, hip=(0.04, -1.80, 0.13), hip_rot=(-1.60, 0.06, 0.16), chest_rot=(-0.10, 0, 0), head_rot=(-0.05, 0.2, 0), free_r=(0.72, -2.25, 0.07), free_l=(-0.62, -2.40, 0.07), foot_r=(0.26, -1.10, 0.30), foot_l=(-0.30, -1.02, 0.45), knee_r=(0.6, 0.4, 1), knee_l=(-0.7, 0.3, 1),
                    at=(side + 0.15, -0.9 - half * 0.8, 0.03), dir=(0.35, 1, 0.0), top=(1, 0, 0.1), elbow_r=(1, 0, 0), elbow_l=(-1, 0, 0), flag_rot=(0, 0, 0))
        flat = pose(land, hip=(0.05, -2.00, 0.125), hip_rot=(-1.53, 0.10, 0.22), chest_rot=(-0.02, 0, 0.08), head_rot=(0.10, 0.35, 0), free_r=(0.78, -2.35, 0.055), free_l=(-0.42, -2.62, 0.055), foot_r=(0.24, -1.22, 0.08), foot_l=(-0.34, -1.30, 0.08), foot_r_rot=(0.4, 0, -0.9), foot_l_rot=(0.4, 0, 0.9), knee_l=(-1, 0.2, 0.5))
        return keys(t, (0, s), (0.14, hit), (0.36, air), (0.52, land), (0.72, flat), (1, flat))
    if clip == "death_spin":
        # A ball in the shoulder turns him right round; he drops on his face.
        half_way = pose(turned(s, 1.35), hip=(-0.04, -0.12, 0.80), chest_rot=(-0.05, 0.12, 0.35), head_rot=(-0.10, 0.1, 0.2), free_r=(0.10, 0.50, 1.20), free_l=(-0.52, -0.30, 1.05), at=s["at"] + vec(0.15 * np.sign(side), 0, -0.25), dir=unit(s["dir"]) + vec(0.5 * np.sign(side), 0, -0.2), flag_rot=(0, 0.2, 0))
        away = base()
        knees = pose(away, hip=(0, 0.16, 0.46), hip_rot=(0.25, 0.08, 0), chest_rot=(0.25, 0, 0), head_rot=(0.30, 0, 0), foot_r=(0.13, -0.24, 0.10), foot_l=(-0.12, -0.20, 0.10), foot_r_rot=(-1.2, 0, 0), foot_l_rot=(-1.2, 0, 0), free_r=(0.34, 0.42, 0.72), free_l=(-0.12, 0.30, 0.95))
        flat = pose(knees, hip=(0, 0.30, 0.135), hip_rot=(1.52, 0.05, 0.12), chest_rot=(0, 0, 0), spine_rot=(0, 0, 0), head_rot=(-0.10, -0.55, 0), foot_r=(0.20, -0.44, 0.09), foot_l=(-0.13, -0.48, 0.09), foot_r_rot=(-1.45, 0, -0.6), foot_l_rot=(-1.45, 0, 0.3), free_r=(0.52, 0.80, 0.05), free_l=(-0.16, 1.22, 0.05),
                    elbow_r=(1, 0, 0.1), elbow_l=(-1, 0.3, 0.1), knee_r=(0.3, 0.2, -1), knee_l=(-0.3, 0.2, -1))
        lies = dict(at=(side + 0.2, 0.35 - half * 0.8, 0.03), dir=(-0.35, 1, 0.0), top=(1, 0, 0.1))
        knees, flat = pose(turned(knees, 2.75), **lies), pose(turned(flat, 2.95), **lies)
        return keys(t, (0, s), (0.26, half_way), (0.52, knees), (0.78, flat), (1, flat))
    if clip == "death_slump":
        # His legs fold; he sits down hard, nods and rolls over.
        buckle = pose(s, hip=(0, -0.12, 0.55), hip_rot=(0.12, 0, s["hip_rot"][2] * 0.5), chest_rot=(0.25, 0, 0), head_rot=(0.20, 0, 0), free_r=(0.12, 0.24, 0.85), free_l=(-0.16, 0.24, 0.80), at=s["at"] + vec(0.15 * np.sign(side), 0, -0.45), dir=unit(s["dir"]) + vec(0.6 * np.sign(side), 0, -0.3))
        lies = dict(at=(side + 0.05, 0.10 - half * 0.8, 0.03), dir=(0.15, 1, 0.0), top=(1, 0, 0.1))
        sat = pose(buckle, hip=(0, -0.26, 0.135), hip_rot=(-0.12, 0, 0), spine_rot=(0.16, 0, 0), chest_rot=(0.24, 0, 0), head_rot=(0.35, 0, 0), foot_r=(0.20, 0.42, 0.08), foot_l=(-0.16, 0.36, 0.08), foot_r_rot=(0.5, 0, -0.5), foot_l_rot=(0.3, 0, 0.3), knee_r=(0.6, 0.2, 1), knee_l=(-0.4, 0.2, 1),
                   free_r=(0.26, -0.02, 0.08), free_l=(-0.10, 0.16, 0.32), elbow_r=(1, -0.5, 0.2), elbow_l=(-1, -0.2, 0.2), **lies)
        nod = add(sat, chest_rot=(0.16, 0, 0), head_rot=(0.28, 0.1, 0), spine_rot=(0.06, -0.06, 0))
        flat = pose(sat, hip=(-0.10, -0.26, 0.155), hip_rot=(0.05, -1.42, 0.25), spine_rot=(0.16, 0, 0), chest_rot=(0.22, 0, 0), head_rot=(0.25, -0.20, 0), foot_r=(0.16, 0.36, 0.16), foot_l=(0.02, 0.30, 0.08), foot_r_rot=(-0.2, 0, 1.2), foot_l_rot=(-0.2, 0, 1.2), knee_r=(-0.1, 1, 0.3), knee_l=(-0.1, 1, 0.1),
                    free_r=(-0.40, 0.26, 0.08), free_l=(-0.72, 0.16, 0.06), elbow_r=(0, 1, 0.5), elbow_l=(-0.2, 1, 0))
        return keys(t, (0, s), (0.18, buckle), (0.32, sat), (0.46, nod), (0.60, nod), (0.84, flat), (1, flat))
    if clip == "death_knees":
        # He sinks to his knees, holds his side, and folds up.
        sunk = pose(s, hip=(0, 0.02, 0.46), hip_rot=(-0.04, 0, s["hip_rot"][2] * 0.3), chest_rot=(0.18, 0, 0), head_rot=(0.25, 0, 0), foot_r=(0.13, -0.38, 0.10), foot_l=(-0.13, -0.36, 0.10), foot_r_rot=(-1.2, 0, 0), foot_l_rot=(-1.2, 0, 0),
                    free_r=(0.06, 0.20, 0.62), free_l=(-0.06, 0.21, 0.60), at=s["at"] + vec(0.15 * np.sign(side), 0.02, -0.5), dir=unit(s["dir"]) + vec(0.6 * np.sign(side), 0.2, -0.3), elbow_r=(1, -0.2, -0.2), elbow_l=(-1, -0.2, -0.2))
        sway = pose(sunk, chest_rot=(-0.05, 0.10, 0), head_rot=(-0.30, 0.12, 0), hip=(0.02, -0.01, 0.45), at=(side, 0.15 - half * 0.8, 0.03), dir=(-0.25, 1, 0.0), top=(1, 0, 0.1))
        fold = pose(sway, hip=(0.02, -0.02, 0.32), hip_rot=(0.80, 0.10, 0.10), spine_rot=(0.20, 0, 0), chest_rot=(0.25, 0, 0), head_rot=(0.35, 0.1, 0), free_r=(0.14, 0.42, 0.14), free_l=(-0.12, 0.44, 0.12), flag_rot=(0.05, 0, 0))
        flat = pose(fold, hip=(0.05, -0.02, 0.27), hip_rot=(1.22, 0.16, 0.16), spine_rot=(0.24, 0, 0), chest_rot=(0.22, 0, 0), head_rot=(0.30, 0.25, 0), free_r=(0.30, 0.62, 0.05), free_l=(-0.22, 0.58, 0.05), elbow_r=(1, -0.1, 0.3), elbow_l=(-1, -0.1, 0.3))
        return keys(t, (0, s), (0.24, sunk), (0.42, sunk), (0.58, sway), (0.80, fold), (0.92, flat), (1, flat))
    knees = pose(s, hip=(0, 0.06, 0.47), hip_rot=(0.12, 0, s["hip_rot"][2] * 0.4), chest_rot=(0.30, 0, 0), head_rot=(0.35, 0, 0), foot_r=(0.12, -0.34, 0.10), foot_l=(-0.12, -0.30, 0.10), foot_r_rot=(-1.2, 0, 0), foot_l_rot=(-1.2, 0, 0),
                 free_r=(0.20, 0.30, 0.80), free_l=(-0.16, 0.26, 0.86), at=s["at"] + vec(0.10 * np.sign(side), 0.02, -0.45), dir=unit(s["dir"]) + vec(0.5 * np.sign(side), 0.2, -0.2), flag_rot=(-0.1, 0, 0))
    tipping = pose(knees, hip=(0, 0.16, 0.38), hip_rot=(0.95, 0.05, 0.0), chest_rot=(0.15, 0, 0), head_rot=(-0.10, 0, 0), free_r=(0.34, 0.70, 0.40), free_l=(-0.32, 0.66, 0.45))
    flat = pose(tipping, hip=(0, 0.16, 0.135), hip_rot=(1.52, 0.0, 0.08), spine_rot=(0.0, 0, 0), chest_rot=(0.0, 0, 0), head_rot=(-0.10, 0.55, 0.0), foot_r=(0.17, -0.60, 0.09), foot_l=(-0.15, -0.58, 0.09),
                foot_r_rot=(-1.45, 0, -0.5), foot_l_rot=(-1.45, 0, 0.4), free_r=(0.44, 0.86, 0.05), free_l=(-0.38, 0.52, 0.05), elbow_r=(1, 0, 0.1), elbow_l=(-1, 0, 0.1), knee_r=(0.3, 0.2, -1), knee_l=(-0.3, 0.2, -1),
                at=(side, 0.2 - half * 0.8, 0.03), dir=(-0.12, 1, 0.0), top=(1, 0, 0.1), flag_rot=(0, 0, 0))
    settle = add(flat, hip=(0, 0, 0.015), chest_rot=(-0.05, 0, 0))
    return keys(t, (0, s), (0.34, knees), (0.46, knees), (0.76, flat), (0.85, settle), (0.95, flat), (1, flat))


# --- On horseback ----------------------------------------------------------

SADDLE = vec(0, -0.05, 1.50)
REINS = {"free_l": vec(-0.05, 0.32, 1.56), "grip_l": 0.0, "elbow_l": vec(-1, -0.6, -0.6)}


def mount(p):
    """Seats a standing pose: the arms keep their place by the body, which
    turns above the hips instead of on the feet."""
    up = SADDLE - p["hip"]
    turn = p["hip_rot"][2]
    q = pose(p, hip=SADDLE, hip_rot=(p["hip_rot"][0], 0, turn * 0.25), at=p["at"] + up, free_r=p["free_r"] + up, free_l=p["free_l"] + up, seat=1)
    q = add(q, spine_rot=(0, 0, turn * 0.45), chest_rot=(0, 0, turn * 0.30))
    for s, side in (("r", 1), ("l", -1)):
        q["foot_" + s] = vec(side * 0.345, 0.10, 0.80)
        q[f"foot_{s}_rot"] = vec(0.12, 0, -side * 0.25)
        q["knee_" + s] = vec(side * 0.75, 1, 0.1)
    return q


def lance(kind):
    """The rider's weapon at rest and levelled, held in the right hand."""
    b = base()
    if kind == "yumi":
        up, _, _ = holds("yumi")
        # Drawn sword in hand-to-hand fighting; the bow stays in the left.
        up = pose(up, at=(-0.42, 0.20, 0.98), dir=(0.10, 0.50, 1), top=(0, 1, -0.5), free_r=(0.24, 0.20, 0.98))
        return up, pose(up, blade=1, free_r=(0.42, 0.22, 1.12), blade_dir=(0.1, 0.6, 0.9), elbow_r=(1, -0.6, -0.5))
    if kind == "yari":
        up = pose(b, at=(0.44, 0.14, -0.10), dir=(0.03, -0.03, 1), grip_r=1, along_r=1.10, elbow_r=(0.9, -1, -0.4))
        level = pose(b, at=(0.40, -1.00, 1.03), dir=(-0.06, 1, -0.02), grip_r=1, along_r=0.98, elbow_r=(1, -1, 0.2), chest_rot=(0.05, 0, -0.10), head_rot=(0, 0, 0.1))
        return up, level
    up = pose(b, at=(0.33, 0.22, 1.10), dir=(0.05, -0.50, 0.85), top=(0, -0.85, -0.5), grip_r=1, along_r=-0.07, elbow_r=(0.9, -1, -0.5))
    level = pose(up, at=(0.40, 0.28, 1.22), dir=(0.10, 0.45, 0.9), top=(0, -0.9, 0.45), chest_rot=(0.06, 0, -0.08))
    return up, level


def hoof(phase, a, duty, lift, center, fold):
    """Fetlock (y, z) and the angle of the hoof through a stride."""
    phase %= 1.0
    if phase < duty:
        t = phase / duty
        off = smooth((t - 0.7) / 0.3)
        return center + a * (1 - 2 * t), 0.11 + 0.05 * off, -0.5 * off
    t = (phase - duty) / (1 - duty)
    s = smooth(t)
    return center + a * (2 * s - 1), 0.11 + 0.05 * (1 - s) + lift * math.sin(math.pi * t) ** 1.2, -0.5 * (1 - s) - fold * math.sin(math.pi * t)


def gait(p, t, clip):
    if clip == "run":
        # Gallop: hind pair, fore pair, then all four in the air.
        start, duty, lift, fold = {"bl": 0.0, "br": 0.12, "fl": 0.36, "fr": 0.50}, 0.19, (0.36, 0.24), 1.5
        beat = math.tau * (t - 0.06)
        p = add(p, h_at=(0, 0, -0.060 + 0.050 * math.cos(math.tau * (t - 0.84))), h_rot=(0.075 * math.sin(beat), 0, 0), h_neck=(0.42 + 0.13 * math.sin(beat + 0.5), 0, 0), h_head=(-0.28 - 0.08 * math.sin(beat + 0.5), 0, 0), h_tail=(1.10, 0, 0))
        p = add(swish(p, beat, up=0.20), h_tail2=(0, 0.06 * math.sin(beat - 1), 0), h_tail3=(0, 0.10 * math.sin(beat - 2), 0))
        a = HORSE_STRIDE["run"] * duty / 2
    elif clip == "canter":
        # Three beats: a hind hoof, a diagonal pair, the other fore, and a leap.
        start, duty, lift, fold = {"bl": 0.0, "br": 0.25, "fl": 0.27, "fr": 0.50}, 0.24, (0.28, 0.19), 1.3
        beat = math.tau * (t - 0.30)
        p = add(p, h_at=(0, 0, -0.050 + 0.040 * math.cos(math.tau * (t - 0.87))), h_rot=(0.060 * math.sin(beat), 0, 0), h_neck=(0.20 + 0.10 * math.sin(beat), 0, 0), h_head=(-0.12 - 0.06 * math.sin(beat), 0, 0), h_tail=(0.72, 0, 0))
        p = add(swish(p, beat, up=0.17), h_tail2=(0, 0.06 * math.sin(beat - 1), 0), h_tail3=(0, 0.10 * math.sin(beat - 2), 0))
        a = HORSE_STRIDE["canter"] * duty / 2
    elif clip == "trot":
        # Two beats: the hooves go in diagonal pairs, with a spring between.
        start, duty, lift, fold = {"bl": 0.0, "fr": 0.01, "br": 0.5, "fl": 0.51}, 0.30, (0.22, 0.15), 1.2
        beat = math.tau * 2 * (t - 0.43)
        p = add(p, h_at=(0, 0, -0.050 + 0.030 * math.cos(beat)), h_rot=(0, 0.012 * math.sin(beat / 2), 0), h_neck=(-0.02 + 0.025 * math.sin(beat), 0, 0), h_head=(0.02, 0, 0), h_tail=(0.38, 0, 0))
        p = swish(swish(p, beat, up=0.07), beat / 2, side=0.10)
        a = HORSE_STRIDE["trot"] * duty / 2
    else:
        # Walk: one hoof after the other, hind before fore on each side.
        start, duty, lift, fold = {"bl": 0.0, "fl": 0.25, "br": 0.5, "fr": 0.75}, 0.62, (0.13, 0.10), 0.8
        beat = math.tau * 2 * t
        p = add(p, h_at=(0.010 * math.sin(beat / 2), 0, -0.028 + 0.010 * math.sin(beat)), h_rot=(0, 0.018 * math.sin(beat / 2), 0), h_neck=(0.10 + 0.05 * math.sin(beat + 0.8), 0, 0), h_head=(-0.05, 0, 0), h_tail=(0.14, 0, 0))
        p = swish(p, beat / 2, side=0.13)
        a = HORSE_STRIDE["walk"] * duty / 2 * 0.80
    for leg, at in start.items():
        rest = REST[f"h_{leg}3"]
        front = leg[0] == "f"
        y, z, toe = hoof(t - at, a, duty, lift[0 if front else 1], rest[1] + (0.05 if front else 0.0), fold)
        p[f"h_{leg}"], p[f"h_{leg}_toe"] = vec(rest[0] * {"run": 0.7, "canter": 0.8}.get(clip, 0.9), y, z), toe
    return p


def swish(p, beat, up=0.0, side=0.0, lag=0.9):
    """A wave that runs down the tail, each part later than the one above it."""
    for k, bone in enumerate(("h_tail", "h_tail2", "h_tail3")):
        a, much = beat - lag * k, (0.6, 0.9, 1.2)[k]
        p = add(p, **{bone: (up * much * math.sin(a), side * much * math.sin(a), 0)})
    return p


def paw(p, amounts):
    """Lifts hooves in place: {leg: (up, forward)}."""
    q = dict(p)
    for leg, (up, ahead) in amounts.items():
        q[f"h_{leg}"] = q[f"h_{leg}"] + vec(0, ahead, up)
        q[f"h_{leg}_toe"] = q[f"h_{leg}_toe"] - 2.4 * up
    return q


def riding(kind, clip, t):
    if clip in ("row", "swim", "tumble"):
        clip = "stand"  # No horse goes to sea.
    tau = math.tau * t
    rest, ready = lance(kind)
    if kind != "yumi":
        # The rider's left hand holds the reins, given by where it is once seated.
        down = {**REINS, "free_l": REINS["free_l"] - (SADDLE - base()["hip"])}
        rest, ready = pose(rest, **down), pose(ready, **down)
    if clip in DEATHS:
        return falling_off(kind, clip, t, mount(rest))
    if clip == "stand":
        b, s = math.sin(tau), math.sin(tau + 1.2)
        p = add(mount(rest), chest_rot=(-0.02 * b, 0, 0), head_rot=(0.012 * b, 0, 0.12 * s), flag_rot=(0.02 * s, 0.02 * b, 0))
        # Now and then it flicks its tail at the flies.
        flick = max(math.sin(tau - 0.6), 0) ** 3
        p = swish(p, 3 * tau, side=0.26 * flick)
        return add(swish(p, tau, side=0.07), h_neck=(0.06 + 0.05 * b, 0, 0.05 * s), h_head=(0.04 * s, 0, 0.05 * b), h_tail=(0.03 + 0.10 * flick, 0, 0))
    if clip == "guard":
        # The horse dances on the spot.
        b, s = math.sin(tau), math.sin(tau + 1.3)
        p = add(mount(ready), at=(0, 0.03 * b, 0.02 * s), free_r=(0.01 * s, 0.03 * b, 0.02 * s), chest_rot=(0.02 * b, 0, 0), h_at=(0.012 * s, 0, 0.012 * b), h_rot=(0.02 * b, 0, 0), h_neck=(-0.05 + 0.06 * b, 0, 0.06 * s), h_head=(0.14 - 0.06 * b, 0, 0), h_tail=(0.25, 0, 0))
        p = swish(p, tau + 1.3, side=0.24)
        lift = lambda x: 0.16 * max(math.sin(tau + x), 0) ** 1.5
        return paw(p, {"fl": (lift(0), 0.02), "br": (lift(0.5) * 0.5, 0), "fr": (lift(math.pi), 0.02), "bl": (lift(math.pi + 0.5) * 0.5, 0)})
    if clip in ("fidget_a", "fidget_b"):
        p = mount(rest)
        if clip == "fidget_a":
            # The horse tosses its head and paws the ground.
            down = add(p, h_neck=(0.42, 0, 0.08), h_head=(0.10, 0, 0), h_tail=(0.1, 0.35, 0), head_rot=(0.15, 0, 0.1))
            toss = add(p, h_neck=(-0.22, 0, -0.05), h_head=(-0.22, 0, 0), h_tail=(0.2, -0.35, 0), chest_rot=(-0.05, 0, 0))
            p = keys(t, (0, p), (0.25, down), (0.45, down), (0.60, toss), (0.72, toss), (1, p))
            return paw(p, {"fr": (0.20 * max(math.sin(math.tau * 3 * t), 0) * (0.15 < t < 0.52), 0.10)})
        # The rider turns in the saddle; the horse shifts its feet.
        left = add(p, chest_rot=(0, 0, 0.35), head_rot=(0, 0, 0.6), h_neck=(0.05, 0, 0.18), h_tail=(0, 0.3, 0))
        right = add(p, chest_rot=(0, 0, -0.25), head_rot=(0.03, 0, -0.55), h_neck=(0.0, 0, -0.14), h_tail=(0, -0.3, 0))
        p = keys(t, (0, p), (0.22, left), (0.44, left), (0.64, right), (0.82, right), (1, p))
        return paw(p, {"bl": (0.10 * max(math.sin(math.tau * 2 * t), 0), 0.0), "fl": (0.10 * max(-math.sin(math.tau * 2 * t), 0), 0.0)})
    if clip == "cheer":
        beat = 0.5 - 0.5 * math.cos(math.tau * 2 * t)
        p = add(mount(rest), chest_rot=(-0.10, 0, -0.08), head_rot=(-0.18, 0, 0.08 * math.sin(tau)), h_neck=(-0.12 - 0.08 * beat, 0, 0.05 * math.sin(tau)), h_head=(0.16, 0, 0), h_tail=(0.25, 0, 0), h_rot=(-0.02 * beat, 0, 0))
        p = swish(p, tau, side=0.22)
        if kind == "yumi":
            p = add(p, free_r=(0.04, 0.0, 0.50 + 0.24 * beat))
        else:
            p = add(p, at=(0, 0.02, 0.20 + 0.28 * beat))
        return paw(p, {"fl": (0.12 * beat, 0.03), "fr": (0.12 * (1 - beat), 0.03)})
    if clip in ("walk", "trot", "canter", "run", "rout"):
        flight = clip == "rout"
        clip = "run" if flight else clip
        run = clip == "run"
        beat = math.tau * (t if run else 2 * t)
        p = gait(mount(ready if clip in ("run", "canter") and kind != "yumi" else rest), t, clip)
        if run:
            # Up in the stirrups and bent forward; the seat evens out the rocking.
            p = add(p, hip=(0, 0.02, 0.05 + 0.02 * math.sin(beat)), hip_rot=(0.30 - 0.06 * math.sin(beat), 0, 0), chest_rot=(0.10, 0, 0), head_rot=(-0.34, 0, 0), at=(0, 0.13, -0.01), free_r=(0, 0.13, -0.02), flag_rot=(-0.10 + 0.05 * math.sin(beat), 0, 0))
        elif clip == "canter":
            # Deep in the saddle, rocking with the horse.
            beat = math.tau * (t - 0.30)
            p = add(p, hip=(0, 0.01, 0.015 + 0.015 * math.cos(math.tau * (t - 0.95))), hip_rot=(0.14 - 0.07 * math.sin(beat), 0, 0), chest_rot=(0.05, 0, 0), head_rot=(-0.17 + 0.03 * math.sin(beat), 0, 0), at=(0, 0.06, 0), free_r=(0, 0.06, 0), flag_rot=(-0.07 + 0.05 * math.sin(beat), 0, 0))
        elif clip == "trot":
            # The rider is thrown up a little after the horse, and gives in the waist.
            beat = math.tau * 2 * (t - 0.50)
            bump = 0.018 * math.cos(beat)
            p = add(p, hip=(0, 0, 0.018 + bump), at=(0, 0, bump), hip_rot=(0.07 + 0.03 * math.sin(beat), 0, 0), chest_rot=(0.02 - 0.03 * math.sin(beat), 0, 0), head_rot=(-0.05, 0, 0), flag_rot=(-0.05 + 0.05 * math.sin(beat), 0, 0))
        else:
            p = add(p, hip_rot=(0.02 + 0.02 * math.sin(beat), 0, 0), flag_rot=(-0.04 + 0.02 * math.sin(beat), 0, 0))
        if flight:
            # Flat on the horse's neck, with a look behind.
            look = max(0.0, math.sin(beat - 0.8)) ** 2
            p = add(p, hip_rot=(0.16, 0, 0), chest_rot=(0.10, 0, 0.30 * look), head_rot=(-0.04, 0, 0.7 * look), h_neck=(0.10, 0, 0))
        return p
    g = mount(ready)
    if clip == "knockdown":
        # Stopped dead by a hedge of spears, the horse rears and comes down hard.
        high = add(paw(pose(g, h_rot=(-0.62, -0.05, 0), h_at=(0, -0.22, 0.16)), {"fl": (0.70, -0.06), "fr": (0.56, -0.18)}), h_neck=(-0.10, 0, 0.12), h_head=(0.50, 0, 0), h_tail=(0.5, 0.2, 0), hip_rot=(0.42, 0, 0), chest_rot=(0.05, 0, 0.05), head_rot=(0.05, 0, 0), at=(0, 0.05, 0.12), free_r=(0.06, 0.05, 0.12), flag_rot=(0.2, 0, 0))
        flail = add(high, h_fl=(0, 0.16, -0.14), h_fr=(0, 0.10, 0.18), h_head=(-0.18, 0, -0.2), h_rot=(0.06, 0.05, 0))
        landed = add(paw(g, {"fl": (0.0, 0.05), "fr": (0.05, -0.05)}), h_rot=(0.08, 0, 0), h_at=(0, -0.05, -0.08), h_neck=(0.25, 0, -0.1), h_head=(-0.1, 0, 0), hip_rot=(0.10, 0, 0), chest_rot=(0.15, 0, 0))
        return keys(t, (0, g), (0.24, high), (0.40, flail), (0.52, high), (0.72, landed), (1, g))
    if clip in ("parry_b", "dodge"):
        shy = dict(h_rot=(-0.10, 0.05, 0), h_at=(0.06, -0.12, 0), h_neck=(-0.22, 0, -0.18), h_head=(0.28, 0, -0.1), h_tail=(0.2, 0.3, 0))
        if clip == "dodge":
            up = paw(add(g, **shy, hip_rot=(-0.05, 0.12, 0), chest_rot=(-0.10, 0.16, 0.10), at=(0.05, -0.12, 0.04), free_r=(0.06, -0.12, 0.05)), {"fl": (0.16, -0.04), "br": (0.06, -0.05)})
        elif kind == "yumi":
            up = pose(add(g, chest_rot=(-0.12, 0, 0.1), h_neck=(-0.12, 0, 0), h_head=(0.2, 0, 0), free_r=(-0.10, 0.06, 0.46)), blade_dir=(-0.95, 0.25, 0.10))
        elif kind == "yari":
            up = pose(add(g, chest_rot=(-0.12, 0, 0.1), h_neck=(-0.12, 0, 0), h_head=(0.2, 0, 0), at=(0.05, 0.10, 0.38)), dir=(-0.30, 0.92, 0.10))
        else:
            up = pose(add(g, chest_rot=(-0.12, 0, 0.1), h_neck=(-0.12, 0, 0), h_head=(0.2, 0, 0), at=(-0.04, 0.04, 0.44)), dir=(-0.95, 0.28, 0.02), top=(0, 0.2, 1))
        jolt = add(up, at=(0, -0.04, -0.09), free_r=(0, -0.04, -0.09), chest_rot=(-0.05, 0, 0))
        return met(t, g, up, jolt if clip == "parry_b" else up, up)
    if clip == "parry":
        up = add(g, hip_rot=(-0.08, 0, 0), chest_rot=(-0.10, 0, 0.18), head_rot=(0.04, 0, -0.15), h_neck=(-0.16, 0, 0.06), h_head=(0.2, 0, 0), h_rot=(-0.03, 0, 0))
        if kind == "yumi":
            up = pose(add(up, free_r=(-0.18, 0.02, 0.18)), blade_dir=(-0.9, 0.3, 0.3))
        elif kind == "yari":
            up = pose(add(up, at=(0.02, 0.0, 0.16)), dir=(-0.35, 0.92, 0.22))
        else:
            up = pose(add(up, at=(-0.12, 0.02, 0.20)), dir=(-0.85, 0.25, 0.40), top=(0.2, -0.6, 0.8))
        return met(t, g, up, add(up, at=(0.04, -0.06, -0.03), free_r=(0.04, -0.06, -0.03), chest_rot=(-0.05, 0, 0.05)), up)
    if clip in ("attack_b", "attack_c"):
        # Down at a man on foot, to the right of the horse or across its neck.
        s = 1 if clip == "attack_b" else -1
        lean = dict(hip_rot=(0.10, 0.10 * s, 0), chest_rot=(0.20, 0.14 * s, -0.22 * s), head_rot=(-0.12, 0, 0.1 * s), flag_rot=(-0.10, 0, 0))
        if kind == "yari":
            draw = pose(add(g, at=(0.03, -0.05, 0.34), chest_rot=(-0.08, 0, -0.15)), dir=(0.10 * s, 0.95, -0.12))
            hit = pose(add(g, **lean, at=(0.0, 0.12, 0.06)), dir=(0.16 * s, 0.92, -0.32))
        elif kind == "katana":
            draw = pose(add(g, at=(-0.10 * s, -0.10, 0.44), chest_rot=(-0.10, 0, 0.25 * s)), dir=(-0.45 * s, -0.55, 0.75), top=(0, -0.6, -0.7))
            hit = pose(add(g, **lean, at=(0.10 * s, 0.14, -0.18)), dir=(0.70 * s, 0.62, -0.50), top=(0.4 * s, 0.4, 0.8))
        else:
            draw = pose(add(g, free_r=(-0.12 * s, -0.10, 0.42), chest_rot=(-0.10, 0, 0.25 * s)), blade_dir=(-0.4 * s, -0.6, 0.8))
            hit = pose(add(g, **lean, free_r=(0.08 * s, 0.12, -0.20)), blade_dir=(0.65 * s, 0.6, -0.55))
        draw = add(draw, h_neck=(-0.10, 0, -0.10 * s), h_head=(0.18, 0, 0))
        hit = add(hit, h_neck=(0.08, 0, -0.14 * s), h_rot=(0.02, 0.03 * s, 0))
        return keys(t, (0, g), (0.30, draw), (0.50, hit), (0.62, hit), (1, g))
    if clip == "attack":
        # The horse half rears and comes down with the blow.
        if kind == "yari":
            draw = add(g, at=(0.02, -0.26, 0.10), chest_rot=(-0.06, 0, -0.18), head_rot=(0, 0, 0.12))
            hit = add(g, at=(-0.04, 0.36, 0.02), dir=(0, 0, -0.20), hip_rot=(0.12, 0, 0), chest_rot=(0.24, 0, 0.32), head_rot=(-0.24, 0, -0.3), flag_rot=(-0.12, 0, 0))
        elif kind == "katana":
            draw = pose(add(g, at=(0.02, -0.20, 0.42), chest_rot=(-0.10, 0, -0.30), head_rot=(0.05, 0, 0.25)), dir=(0.25, -0.75, 0.55), top=(0, -0.5, -0.85))
            hit = pose(add(g, at=(0.02, 0.26, -0.16), hip_rot=(0.12, 0.08, 0), chest_rot=(0.26, 0.10, 0.22), head_rot=(-0.24, 0, -0.2), flag_rot=(-0.12, 0, 0)), dir=(0.15, 0.90, -0.50), top=(0, 0.5, 0.9))
        else:
            draw = pose(add(g, free_r=(0.02, -0.26, 0.40), chest_rot=(-0.10, 0, -0.30), head_rot=(0.05, 0, 0.25)), blade_dir=(0.3, -0.9, 0.5))
            hit = pose(add(g, free_r=(0.0, 0.22, -0.16), hip_rot=(0.12, 0.08, 0), chest_rot=(0.26, 0.10, 0.22), head_rot=(-0.24, 0, -0.2), flag_rot=(-0.12, 0, 0)), blade_dir=(0.1, 0.8, -0.6))
        draw = paw(add(draw, h_rot=(-0.20, 0, 0), h_at=(0, -0.05, 0.05), hip_rot=(0.16, 0, 0), h_neck=(-0.10, 0, 0), h_head=(0.25, 0, 0)), {"fl": (0.34, 0.10), "fr": (0.26, 0.04)})
        hit = add(hit, h_rot=(0.05, 0, 0), h_at=(0, 0.05, -0.05), h_neck=(0.16, 0, 0))
        return keys(t, (0, g), (0.28, draw), (0.50, hit), (0.62, hit), (1, g))
    if clip == "hit":
        reel = add(g, hip_rot=(-0.12, 0.06, 0.05), chest_rot=(-0.24, 0.12, 0.18), head_rot=(-0.20, 0.08, -0.1), at=(0.04, -0.08, 0.06), dir=(0.10, 0, 0.12), free_r=(0.06, -0.10, 0.08), flag_rot=(0.18, 0, 0),
                   h_rot=(-0.07, 0.03, 0), h_at=(0, -0.05, 0), h_neck=(-0.22, 0, 0.12), h_head=(0.30, 0, -0.1), h_tail=(0.3, 0.1, 0))
        return keys(t, (0, g), (0.30, paw(reel, {"fl": (0.12, 0.03)})), (1, g))
    if kind != "yumi":
        return g
    p = mount(archer(clip, t, holds("yumi")[0]))
    # Clear of the horse's neck.
    return add(p, at=(-0.10, -0.04, 0.04), free_r=(-0.10 * p["string"], -0.04 * p["string"], 0.04 * p["string"]), h_neck=(0.18, 0, 0.0), h_head=(-0.05, 0, 0))


def lying(p, h_at, h_rot, limbs):
    """The horse on its side; `limbs` are its legs' shifts, seen from its body."""
    r, c = euler(h_rot), REST["h_body"]
    q = pose(p, h_at=h_at, h_rot=h_rot)
    for leg, shift in limbs.items():
        q[f"h_{leg}"] = c + h_at + r @ (REST[f"h_{leg}3"] + vec(*shift) - c)
    return q


def falling_off(kind, clip, t, s):
    """The horse goes down on its left side and the man beside it."""
    foot = "cav_" + kind
    solved = solve(foot, s)
    s = pose(s, free_r=solved["hand_r"][1], free_l=solved["hand_l"][1], grip_r=0, grip_l=0, prop=0, string=0, blade=0)
    ahead = clip in ("death_front", "death_knees")
    # Where he comes to rest is the end of a foot soldier's death.
    man = dying("yari" if kind == "yari" else "katana", clip, 1.0, base())
    off = vec({"death_side": -2.05, "death_knees": -1.35}.get(clip, -1.55), {"death_front": 0.75, "death_knees": 1.45, "death_side": -0.15, "death_flung": 0.60, "death_slump": -0.30}.get(clip, 0.30), 0)
    down = {k: man[k] for k in ("hip_rot", "spine_rot", "chest_rot", "head_rot", "foot_r_rot", "foot_l_rot", "elbow_r", "elbow_l", "knee_r", "knee_l", "dir", "top", "flag_rot")}
    down |= {k: man[k] + off for k in ("hip", "foot_r", "foot_l", "free_r", "free_l", "at")}
    buckle = lying(s, vec(0, 0.05, -0.20), vec(0.16 if ahead else -0.14, -0.25, 0), {"fl": (0, 0.05, 0.25), "fr": (0, -0.10, 0.30), "bl": (0, 0.05, 0.12), "br": (0, 0.10, 0.10)})
    buckle = add(buckle, h_neck=(-0.35, 0, 0.1), h_head=(0.3, 0, 0), chest_rot=(-0.25, -0.1, 0), hip_rot=(0, -0.15, 0), free_r=(0.12, 0.1, 0.25), free_l=(-0.15, 0.1, 0.25))
    if clip == "death_side":
        # It rears before it falls.
        buckle = add(paw(pose(s, h_rot=(-0.55, -0.12, 0), h_at=(0, -0.18, 0.12)), {"fl": (0.62, -0.10), "fr": (0.50, -0.20)}), h_neck=(-0.25, 0, 0.1), h_head=(0.45, 0, 0), hip_rot=(0.30, 0, 0), chest_rot=(-0.2, 0, 0), free_r=(0.12, 0.1, 0.25), free_l=(-0.10, 0.1, 0.15))
    elif clip == "death_knees":
        # The forelegs give way at once.
        buckle = lying(s, vec(0, 0.22, -0.34), vec(0.42, -0.08, 0), {"fl": (0, -0.30, 0.42), "fr": (0, -0.22, 0.46), "bl": (0, 0.0, -0.10), "br": (0, 0.05, -0.12)})
        buckle = add(buckle, h_neck=(0.25, 0, 0), h_head=(-0.2, 0, 0), hip_rot=(0.30, 0, 0), chest_rot=(0.10, 0, 0), free_r=(0.05, 0.30, 0.20), free_l=(-0.05, 0.30, 0.20))
    legs = {"fl": (0.02, 0.20, 0.18), "fr": (-0.02, 0.05, 0.10), "bl": (0.02, 0.18, 0.12), "br": (-0.02, 0.02, 0.05)}
    rolling = add(lying(buckle, vec(-0.15, 0.10, -0.62), vec(0.0, -1.05, 0), legs), h_neck=(0.3, 0, 0), h_tail=(0.3, 0, 0))
    thrown = pose(rolling, **down)
    thrown = pose(thrown, seat=0.0, hip=vec(-1.10, 0.40, 0.75), foot_r=vec(-0.55, 0.45, 0.55), foot_l=vec(-0.75, 0.55, 0.30), free_r=vec(-1.35, 0.85, 1.0), free_l=vec(-1.55, 0.35, 0.8), hip_rot=man["hip_rot"] * 0.6 + vec(0, -0.4, 0))
    flat = lying(pose(thrown, **down), vec(-0.25, 0.10, -0.80), vec(0.0, -1.50, 0), legs)
    flat = pose(flat, h_neck=(0.30, 0, 0), h_head=(0.10, 0, 0), h_tail=(0.35, 0, 0))
    lift = add(flat, h_neck=(-0.10, -0.22, 0), h_at=(0, 0, 0.02))
    return keys(t, (0, s), (0.24, buckle), (0.52, thrown), (0.74, flat), (0.84, lift), (0.96, flat), (1, flat))


# --- Solving ---------------------------------------------------------------

STRING_BACK = None


def string_back():
    """How far behind the grip the resting string runs."""
    global STRING_BACK
    if STRING_BACK is None:
        p = bow_points(12)
        a, b = p[0], p[-1]
        STRING_BACK = a[1] + (b[1] - a[1]) * (0 - a[2]) / (b[2] - a[2])
    return STRING_BACK


def bend(root, target, pole, upper, lower, front=1):
    """Two-bone limb: rotations of both bones and where it ends. `front` is -1
    for joints that bend backwards at rest."""
    a, b = np.linalg.norm(upper), np.linalg.norm(lower)
    to = target - root
    d = min(max(np.linalg.norm(to), abs(a - b) + 1e-3), (a + b) * 0.998)
    to = unit(to)
    cos = (a * a + d * d - b * b) / (2 * a * d)
    out = unit(pole - to * np.dot(pole, to))
    joint = root + to * a * cos + out * a * math.sqrt(max(1 - cos * cos, 0))
    end = root + to * d
    # Hinge axis, the same way round as at rest.
    axis = unit(np.cross(to, out))
    rest_axis = unit(np.cross(unit(upper + lower), vec(0, front, 0)))
    turn = lambda now, rest: np.column_stack([unit(now), axis, np.cross(unit(now), axis)]) @ np.column_stack([unit(rest), unit(rest_axis - unit(rest) * np.dot(rest_axis, unit(rest))), np.cross(unit(rest), unit(rest_axis - unit(rest) * np.dot(rest_axis, unit(rest))))]).T
    return turn(joint - root, upper), joint, turn(end - joint, lower), end


def solve(kind, p):
    """Pose to {bone: (rotation, position)}."""
    out = solve_man(kind.removeprefix("cav_"), p)
    none = (np.zeros((3, 3)), out["hips"][1])
    if not kind.startswith("cav_"):
        return {**out, **{b: none for b in BONES if b.startswith("h_")}}
    # Seated, the man and all he holds move with the horse's body.
    c = REST["h_body"]
    r, shift = euler(p["h_rot"] * p["seat"]), p["h_at"] * p["seat"]
    out = {b: (r @ m, c + shift + r @ (at - c)) for b, (m, at) in out.items()}
    r = euler(p["h_rot"])
    out["h_body"] = (r, c + p["h_at"])

    def child(name, parent, turn):
        pr, pp = out[parent]
        out[name] = (pr @ turn, pp + pr @ (REST[name] - REST[parent]))

    child("h_neck", "h_body", euler(p["h_neck"]))
    child("h_head", "h_neck", euler(p["h_head"]))
    child("h_tail", "h_body", euler(p["h_tail"]))
    # What the dock lifts and swings, its own weight bends back.
    back = p["h_tail"] * vec(-0.20, -0.25, 0)
    child("h_tail2", "h_tail", euler(p["h_tail2"] + back))
    child("h_tail3", "h_tail2", euler(p["h_tail3"] + back))
    for leg in LEGS:
        one, two, three = (f"h_{leg}{k}" for k in "123")
        front = 1 if leg[0] == "f" else -1
        root = out["h_body"][1] + r @ (REST[one] - c)
        a, joint, b, end = bend(root, p[f"h_{leg}"], r @ vec(0, front, 0), REST[two] - REST[one], REST[three] - REST[two], front)
        out[one], out[two] = (a, root), (b, joint)
        out[three] = (r @ rot(X, p[f"h_{leg}_toe"]), end)
    return out


def grasp(hand, shaft, much):
    """Turns a hand so that its fingers close round a shaft: they do so along
    the hand's y, the forefinger towards the point."""
    if much <= 0.01:
        return hand
    along = unit(hand @ PALM)
    # A wrist bends only so far.
    d = float(np.clip(np.dot(along, shaft), -0.80, 0.80))
    across = shaft - along * np.dot(along, shaft)
    if np.linalg.norm(across) < 1e-3:
        return hand
    y = unit(across) * math.sqrt(1 - d * d) + along * d
    want = frame(unit(y * np.dot(along, y) - along), y)
    turn = want @ hand.T
    angle = math.acos(float(np.clip((np.trace(turn) - 1) / 2, -1, 1)))
    if angle < 1e-3:
        return want
    axis = vec(turn[2, 1] - turn[1, 2], turn[0, 2] - turn[2, 0], turn[1, 0] - turn[0, 1])
    if np.linalg.norm(axis) < 1e-6:
        return want
    return rot(unit(axis), angle * min(much, 1)) @ hand


def twist(turn, axis):
    """How far a rotation turns about an axis."""
    q = np.array([1 + np.trace(turn), turn[2, 1] - turn[1, 2], turn[0, 2] - turn[2, 0], turn[1, 0] - turn[0, 1]])
    return 2 * math.atan2(float(np.dot(q[1:], axis)), float(q[0]))


# Where a held shaft runs through the fist, from the wrist.
PALM = vec(0.0, 0.0, -0.066)


def solve_man(kind, p):
    out = {}

    def child(name, parent, r):
        pr, pp = out[parent]
        out[name] = (pr @ r, pp + pr @ (REST[name] - REST[parent]))

    out["hips"] = (euler(p["hip_rot"]), p["hip"] + REST["hips"] - vec(0, 0, 0.90))
    child("spine", "hips", euler(p["spine_rot"]))
    child("chest", "spine", euler(p["chest_rot"]))
    child("head", "chest", euler(p["head_rot"]))
    child("flag", "chest", euler(p["flag_rot"]))
    wr = frame(p["dir"], p["top"])
    out["weapon"] = (wr, p["at"])
    for s in ("r", "l"):
        ankle = p["foot_" + s]
        pr, pp = out["hips"]
        hip = pp + pr @ (REST["thigh_" + s] - REST["hips"])
        a, knee, b, end = bend(hip, ankle, p["knee_" + s], REST["shin_" + s] - REST["thigh_" + s], REST["foot_" + s] - REST["shin_" + s])
        out["thigh_" + s], out["shin_" + s] = (a, hip), (b, knee)
        toe, _, turn = p[f"foot_{s}_rot"]
        out["foot_" + s] = (rot(Z, turn) @ rot(X, toe), end)
        # The palm, not the wrist, is on the weapon.
        held = p["at"] + wr @ vec(0, 0, p["along_" + s])
        want = p["free_" + s] * (1 - p["grip_" + s]) + held * p["grip_" + s]
        pr, pp = out["chest"]
        shoulder = pp + pr @ (REST["arm_" + s] - REST["chest"])
        shaft, grip = wr @ vec(0, 0, 1), p["grip_" + s]
        if s == "r" and p["blade"] > 0.5:
            shaft, grip = unit(p["blade_dir"]), 1.0
        palm = unit(want - shoulder) * 0.055
        for _ in range(4):
            wrist = want - palm * p["grip_" + s]
            a, elbow, b, end = bend(shoulder, wrist, p["elbow_" + s], REST["fore_" + s] - REST["arm_" + s], REST["hand_" + s] - REST["fore_" + s])
            hand = grasp(b, shaft, grip)
            palm = hand @ PALM
        # Half of the turn of the hand happens in the forearm.
        bone = unit(end - elbow)
        b = rot(bone, 0.5 * twist(hand @ b.T, bone)) @ b
        out["arm_" + s], out["fore_" + s], out["hand_" + s] = (a, shoulder), (b, elbow), (hand, end)
    none = (np.zeros((3, 3)), out["hips"][1])
    hand = out["hand_r"][1]
    fist = hand + out["hand_r"][0] @ PALM
    out["nock"] = out["prop"] = out["blade"] = none
    if kind == "yumi":
        slack = p["at"] + wr @ vec(0, string_back(), 0)
        nock = slack + (fist - slack) * p["string"]
        out["nock"] = (wr, nock)
        if p["prop"] > 0.5:
            # On the string the arrow points past the grip, else it hangs from the hand.
            aim = p["at"] + wr @ vec(0.012, 0, 0.03) - nock if p["string"] > 0.5 else vec(-0.3, 0.7, -0.5)
            out["prop"] = (frame(aim, wr @ vec(0, 0, 1)), nock if p["string"] > 0.5 else fist)
    elif kind == "teppo" and p["prop"] > 0.5:
        out["prop"] = (wr, p["at"] + wr @ vec(0, 0.012, p["ram"]))
    if p["blade"] > 0.5:
        out["blade"] = (frame(p["blade_dir"], vec(0, -1, 0.2)), fist)
    return out


def skin_matrices(solved):
    """(bones, 3, 4): from the model at rest to the pose."""
    m = np.zeros((len(BONES), 3, 4))
    for i, name in enumerate(BONES):
        r, at = solved[name]
        m[i, :, :3] = r
        m[i, :, 3] = at - r @ REST[name]
    return m


def bake(kind):
    """Yields (clip, frames × bones × 3 × 4). Repeating clips leave out the
    last frame, which equals the first."""
    for name, n, loop in clips(kind):
        times = [i / (n if loop else n - 1) for i in range(n)]
        yield name, np.stack([skin_matrices(solve(kind, clip_pose(kind, name, t))) for t in times])
