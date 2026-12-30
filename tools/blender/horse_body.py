"""The horse without its tack: a stocky Kiso, sculpted. Faces +y."""
import numpy as np

from sculpt import Clay, ball, cone
from shapes import unit, vec
from skeleton import B, REST

# The head: along the nose, and out of the forehead.
TOP, NOSE = vec(0, 0.90, 1.715), unit(vec(0, 0.42, -0.36))
BROW = unit(vec(0, 0.36, 0.42))


def at(t, f, x=0.0):
    """A place on the head: along the nose, out of the forehead, sideways."""
    return TOP + NOSE * t + BROW * f + vec(x, 0, 0)


EYE = at(0.150, 0.010, 0.0660)
TILT, EYEBALL = unit(NOSE + BROW * 0.22), (0.0155, 0.0235, 0.0140)
UP = np.cross(vec(1, 0, 0), TILT)


def body():
    c = Clay()
    # Ribs, loins, belly.
    c.add(ball((0, 0.06, 1.045), (0.238, 0.46, 0.300)))
    c.add(ball((0, -0.24, 1.055), (0.236, 0.42, 0.262)), 0.10)
    c.add(ball((0, 0.12, 0.93), (0.190, 0.34, 0.205)), 0.08)
    # Withers and back.
    c.add(cone((0, 0.36, 1.285), (0, 0.02, 1.235), (0.045, 0.075), (0.060, 0.065)), 0.09)
    # Croup: two rounded halves with a groove between.
    c.add(ball((0.078, -0.50, 1.150), (0.142, 0.285, 0.190), y=(0, 1, 0.18)), 0.07)
    c.add(ball((0.100, -0.70, 1.085), (0.105, 0.115, 0.185)), 0.06)
    c.add(cone((0, -0.72, 1.255), (0, -0.83, 1.225), 0.040, 0.030), 0.05)
    # Shoulder blade, point of the shoulder, breast.
    c.add(cone((0.105, 0.31, 1.250), (0.138, 0.50, 1.020), (0.052, 0.085), (0.062, 0.085)), 0.06)
    c.add(ball((0.116, 0.505, 1.040), (0.058, 0.060, 0.085)), 0.07)
    c.add(ball((0.062, 0.495, 0.965), (0.072, 0.084, 0.120)), 0.08)
    # The breast runs down between the forelegs to the girth.
    c.add(cone((0.055, 0.470, 0.900), (0.050, 0.300, 0.810), (0.066, 0.062), (0.060, 0.050)), 0.08)
    c.add(ball((0.0, 0.44, 1.08), (0.145, 0.19, 0.200)), 0.09)
    # Neck: deep at the shoulder, a thick crest, a clean throat.
    c.add(cone((0, 0.38, 1.170), (0, 0.63, 1.400), (0.120, 0.225), (0.080, 0.158)), 0.09)
    c.add(cone((0, 0.63, 1.400), (0, 0.835, 1.625), (0.080, 0.158), (0.062, 0.110)), 0.05)
    c.add(cone((0, 0.50, 1.160), (0, 0.665, 1.380), (0.070, 0.085), (0.052, 0.080)), 0.09)
    c.add(cone((0, 0.34, 1.360), (0, 0.63, 1.590), (0.042, 0.070), (0.040, 0.066)), 0.10)
    c.add(cone((0, 0.60, 1.555), (0, 0.845, 1.745), (0.040, 0.066), (0.036, 0.055)), 0.10)
    # Elbow and forearm. In front the breast runs on into the leg.
    c.add(cone((0.128, 0.485, 0.980), (0.146, 0.445, 0.720), (0.056, 0.060), (0.040, 0.044)), 0.07)
    c.add(cone((0.150, 0.49, 0.985), (0.148, 0.350, 0.845), (0.060, 0.085), (0.052, 0.064)), 0.05)
    c.add(cone((0.150, 0.385, 0.880), (0.146, 0.440, 0.560), (0.056, 0.080), (0.038, 0.045)), 0.05)
    c.add(ball((0.158, 0.440, 0.765), (0.042, 0.050, 0.130)), 0.04)
    c.add(ball((0.146, 0.372, 0.755), (0.036, 0.034, 0.120)), 0.03)
    foreleg(c)
    # Thigh, stifle, buttock.
    c.add(cone((0.112, -0.50, 1.060), (0.150, -0.405, 0.810), (0.098, 0.190), (0.064, 0.080)), 0.09)
    c.add(cone((0.112, -0.695, 1.045), (0.144, -0.620, 0.770), (0.080, 0.100), (0.054, 0.076)), 0.06)
    c.add(ball((0.156, -0.372, 0.835), (0.042, 0.040, 0.055)), 0.08)
    # Gaskin, and the tendon that stands out behind it.
    c.add(cone((0.150, -0.460, 0.830), (0.150, -0.645, 0.580), (0.068, 0.104), (0.039, 0.051)), 0.07)
    c.add(ball((0.166, -0.485, 0.745), (0.036, 0.052, 0.110), y=(0, 0.80, -0.59)), 0.04)
    c.add(cone((0.148, -0.625, 0.760), (0.150, -0.712, 0.585), (0.017, 0.024), (0.014, 0.018)), 0.035)
    hindleg(c)
    # The fold of the flank, and between the forelegs.
    c.cut(ball((0.0, 0.615, 0.900), (0.016, 0.05, 0.110)), 0.05)
    # Ribs show a little, muscles over the shoulder too.
    c.warp(relief)
    return c


def relief(p):
    """How deep the furrows between the muscles are, in metres."""
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    bump = lambda cy, cz, ry, rz: np.exp(-(((y - cy) / ry) ** 2) - ((z - cz) / rz) ** 2)
    side = np.clip((x - 0.10) / 0.08, 0, 1)
    ribs = 0.0014 * np.sin((y + 0.25 * (z - 1.0)) * 72) * bump(-0.04, 1.02, 0.20, 0.13)
    # The furrow before the shoulder blade, behind the arm, and round the thigh.
    furrow = lambda ay, az, by, bz, wide, deep: deep * np.exp(-((((y - ay) * (bz - az) - (z - az) * (by - ay)) / np.hypot(by - ay, bz - az) / wide) ** 2)) * np.exp(-((((y - (ay + by) / 2) * (by - ay) + (z - (az + bz) / 2) * (bz - az)) / np.hypot(by - ay, bz - az) ** 2 * 1.9) ** 4))
    lines = furrow(0.40, 1.34, 0.60, 1.10, 0.022, 0.0080) + furrow(0.17, 1.22, 0.27, 0.90, 0.026, 0.0085) + furrow(0.25, 1.24, 0.46, 1.00, 0.016, 0.0035)
    lines += furrow(-0.23, 1.12, -0.30, 0.84, 0.030, 0.0080) + furrow(-0.55, 1.18, -0.60, 0.86, 0.020, 0.0070)
    # Between the long and the short head behind the shoulder, over the elbow,
    # along the loins, and down the buttock.
    lines += furrow(0.30, 1.16, 0.40, 0.90, 0.018, 0.0060) + furrow(0.50, 1.08, 0.47, 0.86, 0.018, 0.0060)
    lines += furrow(-0.02, 1.24, -0.36, 1.27, 0.018, 0.0040) + furrow(-0.70, 1.12, -0.66, 0.84, 0.018, 0.0065) + furrow(-0.38, 1.16, -0.48, 0.92, 0.022, 0.0045)
    # Two on the neck: above the windpipe, and below the crest.
    neck = np.clip((x - 0.035) / 0.03, 0, 1) * smooth(0.40, 0.52, y)
    slim = furrow(0.52, 1.20, 0.82, 1.50, 0.030, 0.0025) + furrow(0.44, 1.40, 0.78, 1.66, 0.022, 0.0050)
    # Down the forearm and the gaskin.
    limb = np.clip((x - 0.13) / 0.03, 0, 1) * smooth(0.55, 0.62, z) * smooth(0.90, 0.80, z)
    low = furrow(0.425, 0.86, 0.425, 0.60, 0.010, 0.0045) + furrow(-0.52, 0.84, -0.62, 0.62, 0.012, 0.0050)
    return (lines - ribs) * side + slim * neck + low * limb


def foreleg(c):
    x = 0.146
    c.add(ball((x, 0.452, 0.505), (0.041, 0.044, 0.054)), 0.030)
    c.add(ball((x, 0.420, 0.520), (0.026, 0.020, 0.028)), 0.015)
    c.add(cone((x, 0.450, 0.470), (x, 0.440, 0.185), (0.0305, 0.0300), (0.0285, 0.0275)), 0.028)
    c.add(cone((x, 0.420, 0.470), (x, 0.410, 0.180), (0.0145, 0.0165), (0.0145, 0.0170)), 0.010)
    fetlock(c, x, 0.430)


def hindleg(c):
    x = 0.150
    c.add(ball((x, -0.660, 0.525), (0.040, 0.054, 0.066)), 0.030)
    c.add(ball((x, -0.712, 0.575), (0.021, 0.024, 0.030)), 0.022)
    c.add(cone((x, -0.655, 0.480), (x, -0.598, 0.185), (0.0330, 0.0340), (0.0295, 0.0295)), 0.028)
    c.add(cone((x, -0.695, 0.520), (x, -0.628, 0.180), (0.0145, 0.0180), (0.0145, 0.0170)), 0.012)
    fetlock(c, x, -0.608)


def fetlock(c, x, y):
    c.add(ball((x, y, 0.148), (0.0370, 0.0400, 0.040)), 0.020)
    c.add(ball((x, y - 0.026, 0.135), (0.020, 0.018, 0.024)), 0.012)
    c.add(cone((x, y + 0.004, 0.130), (x, y + 0.036, 0.066), (0.0315, 0.0300), (0.0385, 0.0395)), 0.020)
    c.add(ball((x, y + 0.036, 0.064), (0.0435, 0.0480, 0.012)), 0.008)
    # The hoof: a cone cut off, steeper behind.
    c.add(cone((x, y + 0.036, 0.055), (x, y + 0.052, 0.012), (0.0425, 0.0475), (0.0545, 0.0650)), 0.004)
    c.cut(ball((x, y, -0.300), (0.4, 0.4, 0.300)), 0.002)


def head(c):
    c.add(ball(at(0.085, -0.030), (0.074, 0.125, 0.090), y=NOSE), 0.05)
    # Forehead and the straight bone of the nose.
    c.add(cone(at(0.09, 0.010), at(0.300, 0.018), (0.065, 0.048), (0.042, 0.042)), 0.05)
    c.add(cone(at(0.300, 0.018), at(0.455, 0.004), (0.042, 0.042), (0.040, 0.036)), 0.04)
    # Cheek and lower jaw: round and heavy behind, slim before the lips.
    c.add(ball(at(0.150, -0.080, 0.036), (0.034, 0.106, 0.090), y=NOSE), 0.03)
    c.add(cone(at(0.225, -0.088, 0.018), at(0.440, -0.062, 0.012), (0.027, 0.040), (0.024, 0.027)), 0.045)
    c.add(cone(at(0.260, -0.040), at(0.420, -0.034), (0.042, 0.044), (0.041, 0.040)), 0.03)
    # The ridge below the eye, and the bone round it.
    c.add(cone(at(0.160, -0.014, 0.054), at(0.300, -0.030, 0.036), 0.0120, 0.0090), 0.030)
    c.add(ball(at(0.128, 0.026, 0.056), (0.021, 0.042, 0.028), y=NOSE), 0.026)
    c.cut(ball(at(0.085, 0.022, 0.080), (0.014, 0.030, 0.017), y=NOSE), 0.026)
    # Muzzle, square before the nostrils; the upper lip hangs over the lower.
    c.add(ball(at(0.462, -0.016), (0.049, 0.062, 0.049), y=NOSE), 0.035)
    c.add(ball(at(0.500, -0.022, 0.016), (0.029, 0.034, 0.040), y=NOSE), 0.020)
    c.add(ball(at(0.462, -0.078, 0.008), (0.028, 0.040, 0.023), y=NOSE), 0.016)
    c.cut(cone(at(0.540, -0.062, 0.0), at(0.448, -0.057, 0.048), 0.0030, 0.0020), 0.007)
    # Nostrils: a wide rim round a comma.
    c.add(ball(at(0.474, 0.006, 0.036), (0.014, 0.032, 0.021), y=unit(NOSE + BROW * 0.35)), 0.016)
    c.cut(ball(at(0.484, 0.004, 0.047), (0.014, 0.0215, 0.0110), y=unit(NOSE + BROW * 0.5)), 0.007)
    # The eye between its lids. The upper one is heavy and shades it.
    c.add(ball(EYE - vec(0.005, 0, 0), (0.0200, 0.0320, 0.0250), y=NOSE), 0.014)
    c.add(ball(EYE + vec(0.0020, 0, 0), EYEBALL, y=TILT), 0.0005)
    lid = [EYE + TILT * t + UP * u + vec(x, 0, 0) for t, u, x in ((-0.0270, 0.0020, 0.0040), (-0.0080, 0.0125, 0.0115), (0.0100, 0.0110, 0.0105), (0.0270, -0.0020, 0.0010))]
    for a, b in zip(lid, lid[1:]):
        c.add(cone(a, b, 0.0062, 0.0062), 0.005)
    # Ears: small, hollow in front, their tips turned inwards.
    root = at(0.004, -0.004, 0.037)
    mid, tip = root + vec(0.014, 0.008, 0.068), root + vec(0.015, 0.026, 0.134)
    c.add(cone(root, mid, (0.028, 0.026), (0.0245, 0.0190)), 0.022)
    c.add(cone(mid, tip, (0.0245, 0.0175), (0.0075, 0.0065)), 0.012)
    c.cut(cone(mid + vec(0.003, 0.020, -0.028), tip + vec(-0.001, 0.013, -0.014), (0.017, 0.015), (0.005, 0.005)), 0.006)


def whole():
    c = body()
    head(c)
    return c


def face(p):
    """The head has more to show than the flanks. So little weight already
    doubles its share of the triangles, to a third of them."""
    return 0.004 * smooth(1.36, 1.46, p[:, 2]) * smooth(0.80, 0.90, p[:, 1])


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def skin(p):
    """The two bones that a point at rest follows."""
    x, y, z = p
    side = "r" if x >= 0 else "l"
    along = float(np.clip(np.dot(p - vec(0, 0.42, 1.14), vec(0, 0.51, 0.56)) / 0.5737, 0, 1.4))
    if y > 0.38 and z > 1.02 and along > 0.02:
        # The head begins at a line from the poll down to the throat, below
        # which the neck falls back.
        up = smooth(-0.07, 0.07, y - 0.835 - 0.9 * max(0, 1.50 - z))
        if up > 0:
            return (B["h_neck"], B["h_head"], float(up))
        return (B["h_body"], B["h_neck"], float(smooth(-0.04, 0.60, along)))
    # The root of the tail moves with it.
    if y < -0.74 and z > 1.10 and abs(x) < 0.07:
        return (B["h_body"], B["h_tail"], float(smooth(-0.745, -0.80, y) * smooth(0.07, 0.04, abs(x)) * smooth(1.10, 1.16, z)))
    leg = "h_f" if y > 0.05 else "h_b"
    one, two, hoof = (REST[f"{leg}r{k}"] for k in "123")
    name = [f"{leg}{side}{k}" for k in "123"]
    q = vec(abs(x), y, z)
    if z < hoof[2] + 0.045:
        return (B[name[1]], B[name[2]], float(smooth(hoof[2] + 0.045, hoof[2] - 0.015, z)))
    if z < two[2] + 0.055:
        return (B[name[0]], B[name[1]], float(smooth(two[2] + 0.055, two[2] - 0.045, z)))
    f = np.clip((one[2] - z) / (one[2] - two[2]), 0, 1)
    axis = one + (two - one) * f
    near = smooth(0.24, 0.13, np.hypot((q[0] - axis[0]) * 1.4, q[1] - axis[1]))
    high = smooth(1.08, 0.74, z) if leg == "h_f" else smooth(1.14, 0.76, z)
    return (B["h_body"], B[name[0]], float(near * high))


def paint(where, noise):
    """The coat at points (N, 3) with x >= 0: colour, white, height in texels,
    roughness, points. The game gives every horse a coat of its own, so the
    colour is only light and dark. `white` is how soon a place turns white: a
    horse with a little white has it only where this is near 1. `points` is
    where a bay is black; from 0.9 on it is no hair at all, but hoof or eye."""
    x, y, z = where.T
    n = len(where)
    toward, up = (where - TOP) @ NOSE, (where - TOP) @ BROW
    head = (y > 0.72) & (z > 1.25)
    front, hind = REST["h_fr2"], REST["h_br2"]
    coarse, mid, fine = noise(where * 5, 1), noise(where * 17, 2), noise(where * (150, 45, 60), 3)
    # Hair lies backwards and down, in locks of a finger's width and finer.
    locks = noise(where * (110, 26, 55), 4)
    color = np.full((n, 3), 0.72) * (0.83 + 0.20 * coarse + 0.07 * mid + 0.12 * (fine - 0.5) + 0.08 * (locks - 0.5))[:, None]
    # Light coming from above has bleached the back; what is deep stays dark.
    furrows = np.clip(relief(where) / 0.009, -0.4, 1.2) * (z > 0.55)
    color *= ((0.90 + 0.20 * smooth(0.85, 1.25, z)) * (1 - 0.17 * furrows))[:, None]
    # Dapples over the ribs and the croup, where a well fed horse has them.
    cells = np.abs(2 * noise(where * 26, 5) - 1)
    dapple = smooth(0.45, 0.10, cells) * smooth(0.90, 1.05, z) * (y < 0.45) * ~head
    color *= (1 - 0.10 * dapple)[:, None]
    # A groomed coat gleams; where he sweats, on neck, breast and flanks, it is
    # dark and wet.
    sweat = smooth(0.50, 0.75, 0.6 * noise(where * 9, 6) + 0.4 * mid) * np.maximum(smooth(0.34, 0.56, y) * smooth(1.62, 1.35, z), smooth(0.98, 0.84, z) * (z > 0.74)) * ~head
    color *= (1 - 0.12 * sweat)[:, None]
    rough = 0.60 + 0.14 * mid + 0.16 * (locks - 0.5) + 0.08 * furrows - 0.10 * sweat
    height = 1.4 * fine + 0.8 * locks
    leg = z < 0.80
    # Dark points: legs, muzzle, the rims of ears and eyes. A pale belly.
    dark = np.where(leg, smooth(0.62, 0.40, z + 0.10 * (mid - 0.5)), 0) * 0.80
    muzzle = np.where(head, smooth(0.37, 0.48, toward + 0.03 * (mid - 0.5)), 0)
    dark = np.maximum(dark, muzzle * 0.74)
    around = np.sqrt((((where - EYE) @ np.stack([vec(1, 0, 0), TILT, np.cross(vec(1, 0, 0), TILT)]).T / np.array(EYEBALL)) ** 2)[:, 1:].sum(-1))
    around = np.where(head & (x > 0.045), around, 9)
    dark = np.maximum(dark, smooth(2.0, 1.2, around) * 0.45)
    # Ears darken towards their tips.
    ear = head & (toward < 0.03) & (x > 0.025)
    dark = np.maximum(dark, np.where(ear, 0.45 * smooth(0.055, 0.150, up + toward * -0.6), 0))
    # Only a little of it here: how dark they are depends on the coat.
    color *= (1 - 0.15 * dark)[:, None]
    points = np.clip(dark, 0, 0.80)
    belly = smooth(0.92, 0.76, z) * ((y < 0.36) & (y > -0.30) & (z > 0.66))
    color *= (1 + 0.16 * belly)[:, None]
    # Sweat and dust under the tack and between the legs.
    color *= (1 - 0.20 * np.exp(-(((x - 0.05) / 0.07) ** 2)) * ((z < 0.95) & (z > 0.55)))[:, None]
    # Veins on the face, the breast and the insides of the legs.
    vein = np.exp(-((((toward - 0.27) * 0.35 + (up + 0.030)) / 0.0070) ** 2)) * head * (x > 0.03) * (np.abs(toward - 0.30) < 0.09)
    height += 1.2 * vein
    # And a net of finer ones where the skin is thin: shoulder, belly, thighs.
    net = (1 - np.abs(2 * noise(where * (9, 7, 11) + 0.5 * mid[:, None], 7) - 1)) ** 14
    thin = smooth(1.15, 1.00, z) * smooth(0.52, 0.66, z) * smooth(0.40, 0.62, noise(where * 4, 8))
    height += 2 * net * thin
    # Hooves: horn with rings.
    hoof = z < 0.054
    horn = 0.85 + 0.15 * np.sin(z * 900)
    color[hoof] = (np.array([0.62, 0.56, 0.50]) * 0.42)[None] * (horn * (0.75 + 0.5 * coarse))[hoof, None]
    rough = np.where(hoof, 0.42, rough)
    height = np.where(hoof, 2.5 * horn + mid, height)
    # The eye: brown so dark that it hardly shows, black rims. Its shine is
    # painted: were it smooth, the game would mirror a flat grey sky in it.
    # The upper lid cuts straight across it, higher in front.
    under = (where - EYE) @ UP < 0.0085 - 0.16 * np.abs((where - EYE) @ TILT - 0.002)
    eye = (around < 0.93) & under
    lid = (around < 1.16) & ~eye
    color[lid] = 0.060
    points = np.where(hoof | eye | lid, 1.0, points)
    rough = np.where(lid, 0.60, rough)
    iris = np.array([0.110, 0.060, 0.038]) * (1.0 - 0.80 * smooth(0.62, 0.42, around[eye]))[:, None]
    # The sky in it, brightest above; the game's light is too coarse for that.
    over = (where[eye] - EYE) @ UP
    glint = np.exp(-((over - 0.0040) / 0.0024) ** 2 - ((toward[eye] - 0.150) / 0.0060) ** 2)
    color[eye] = iris + 0.03 * smooth(-0.004, 0.012, over)[:, None] + np.array([0.36, 0.40, 0.44]) * glint[:, None]
    rough, height = np.where(eye, 0.55, rough), np.where(eye, 0, height)
    nostril = head & (np.linalg.norm((where - at(0.483, 0.004, 0.036)) / 0.0165, axis=1) < 1)
    color[nostril] *= 0.25
    lips = head & (np.abs(up + 0.052 - (toward - 0.485) * -0.05) < 0.0035) & (toward > 0.43)
    color[lips] *= 0.45
    # White on the face, from a star over a stripe and a blaze to a bald face;
    # `need` is how much of it a horse must have to be white here.
    ragged = 0.010 * (mid - 0.5) + 0.004 * (fine - 0.5)
    within = lambda a, b: 9.0 * (1 - smooth(a - 0.03, a + 0.01, toward) * smooth(b + 0.03, b - 0.01, toward))
    star = 0.05 + 0.20 * np.hypot(x + ragged, (toward - 0.115) * 0.75) / 0.024
    stripe = 0.30 + 0.20 * (x + ragged) / 0.011 + within(0.09, 0.40)
    blaze = 0.52 + 0.43 * (x + ragged - 0.012) / 0.040 + within(0.07, 0.47)
    face = np.where(head & (up > -0.01), np.minimum(np.minimum(star, stripe), np.maximum(blaze, 0.52)), 1)
    # On the legs from the hoof upwards: a coronet, a sock, a stocking.
    sock = np.where(leg & (z < 0.60), 0.08 + 0.87 * (z - 0.054 + 0.07 * (mid - 0.5) + 0.02 * (fine - 0.5)) / 0.45, 1)
    white = 1 - np.clip(np.where(leg, sock, face), 0, 1)
    white = np.where(hoof, 1.0, white) * ~eye * ~lid * ~nostril
    return np.clip(color, 0, 1), white, height, np.clip(rough, 0.05, 1), points
