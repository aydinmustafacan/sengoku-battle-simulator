"""The skeleton: where the joints are at rest. Bones have no rotation at rest."""
from shapes import vec

BONES = [
    "hips", "spine", "chest", "head",
    "arm_l", "fore_l", "hand_l", "arm_r", "fore_r", "hand_r",
    "thigh_l", "shin_l", "foot_l", "thigh_r", "shin_r", "foot_r",
    "weapon",  # spear, bow or gun
    "flag",
    "prop",  # arrow or ramrod
    "nock",  # middle of the bowstring
    "blade",  # sword drawn for hand-to-hand fighting
]
B = {name: i for i, name in enumerate(BONES)}

REST = {
    "hips": vec(0, 0, 0.92),
    "spine": vec(0, 0, 1.02),
    "chest": vec(0, 0, 1.18),
    "head": vec(0, 0, 1.43),
    "arm_r": vec(0.185, 0, 1.345),
    "fore_r": vec(0.235, -0.01, 1.085),
    "hand_r": vec(0.250, 0.045, 0.850),
    "thigh_r": vec(0.09, 0, 0.90),
    "shin_r": vec(0.095, 0.015, 0.49),
    "foot_r": vec(0.095, -0.01, 0.085),
    # These are modelled around their own origin.
    "weapon": vec(0, 0, 0),
    "prop": vec(0, 0, 0),
    "nock": vec(0, 0, 0),
    "blade": vec(0, 0, 0),
    "flag": vec(0, -0.17, 1.10),
}
for _name in ("arm", "fore", "hand", "thigh", "shin", "foot"):
    REST[_name + "_l"] = REST[_name + "_r"] * vec(-1, 1, 1)


def on(a, b=None, w=0.0):
    """Skin: follows bone `a`, with a share `w` of bone `b`."""
    return (B[a], B[b or a], w)
