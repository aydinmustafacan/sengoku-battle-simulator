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
    # The horse. Legs: front and back, left and right; shoulder or thigh, shin, hoof.
    "h_body", "h_neck", "h_head", "h_tail",
    "h_fl1", "h_fl2", "h_fl3", "h_fr1", "h_fr2", "h_fr3",
    "h_bl1", "h_bl2", "h_bl3", "h_br1", "h_br2", "h_br3",
    # The rest of its tail, below the dock.
    "h_tail2", "h_tail3",
]
# Held things, which don't shade the body.
PROPS = ("weapon", "flag", "prop", "nock", "blade")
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
    "h_body": vec(0, 0, 1.08),
    "h_neck": vec(0, 0.50, 1.20),
    "h_head": vec(0, 0.93, 1.70),
    "h_tail": vec(0, -0.76, 1.24),
    "h_tail2": vec(0, -0.925, 1.02),
    "h_tail3": vec(0, -0.930, 0.74),
    "h_fr1": vec(0.150, 0.42, 1.00),
    "h_fr2": vec(0.145, 0.45, 0.50),
    "h_fr3": vec(0.145, 0.43, 0.11),
    "h_br1": vec(0.150, -0.50, 1.02),
    "h_br2": vec(0.150, -0.66, 0.52),
    "h_br3": vec(0.150, -0.58, 0.11),
}
for _name in ("h_f", "h_b"):
    for _part in "123":
        REST[_name + "l" + _part] = REST[_name + "r" + _part] * vec(-1, 1, 1)
for _name in ("arm", "fore", "hand", "thigh", "shin", "foot"):
    REST[_name + "_l"] = REST[_name + "_r"] * vec(-1, 1, 1)


def on(a, b=None, w=0.0):
    """Skin: follows bone `a`, with a share `w` of bone `b`."""
    return (B[a], B[b or a], w)
