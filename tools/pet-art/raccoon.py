"""Raccoon: parts and poses on a 32x32 grid, axis of symmetry between cols 13|14."""

from pixel import (
    Canvas, O, D, P, L, S, B, K, A, W, M, C, Y,
    ellipse, blob, paint, fill, HEART,
)

PALETTE = {
    O: "#17112E",  # outline: deep navy
    D: "#4A3F8F",  # shadow: dark violet
    P: "#7A70C2",  # primary fur: purple-grey
    L: "#ABA4EA",  # highlight: lavender
    S: "#FBEEDA",  # face: cream
    B: "#F6DFA4",  # belly: pale yellow
    K: "#342C66",  # mask, tail rings: dark violet-navy
    A: "#F2798C",  # inner ears, blush: coral
    W: "#FFFFFF",  # eye glints
    M: "#C8324F",  # mouth
    C: "#6FD3F5",  # fx cool: sweat, shiver
    Y: "#FFC247",  # fx warm: sparkle, zzz
}

CX = 14.0

EAR = """
.OO......
OLPOO....
OLAAPO...
OPAAAPO..
OPAAAAPO.
OPAAAAPO.
OPPAAAPO.
"""

EAR_DROOP = """
.........
.........
OOOO.....
OLPPOO...
.OAAAPO..
.OPAAAPO.
..OPAAPO.
"""

EYES = {
    "open": ".OO.\nOWWO\nOWOO\n.OO.",
    "look_up": "OWWO\nOWOO\n.OO.\n....",
    "blink": "....\n....\nOOOO\n....",
    "happy": "....\n.WW.\nW..W\n....",
    "tired": "....\nOOOO\nOWOO\n.OO.",
    "closed": "....\nW..W\n.WW.\n....",
    "squeeze": "WW..\n..WW\nWW..\n....",
}

MOUTHS = {
    "smile": "..OO..\n......\n.O..O.\n..OO..",
    "open": "..OO..\n......\n.OOOO.\n.OMMO.\n..OO..",
    "frown": "..OO..\n......\n..OO..\n.O..O.",
    "flat": "..OO..\n......\n.OOOO.",
    "wavy": "..OO..\n......\n.O.O..\nO.O.O.",
    "pant": "..OO..\n......\n.OOOO.\n.OMMO.\n.OAAO.\n..OO..",
    "sleep": "..OO..\n......\n..OO..",
}

FX = {
    "sparkle": ("..Y..\n..Y..\nYY.YY\n..Y..\n..Y..", 26, 1),
    "heart": (HEART, 25, 1),
    "sparkle_small": ("Y.Y\n.Y.\nY.Y", 27, 2),
    "sweat": (".C.\nCCC\nCWC\n.C.", 26, 4),
    "sweat_low": (".C.\nCCC\nCWC\n.C.", 26, 6),
    "zz_small": ("YYY\n.Y.\nYYY", 27, 9),
    "zz_big": ("YYYY\n..Y.\n.Y..\nYYYY", 25, 4),
    "shiver_l": ("C.\n.C\nC.\n.C", 0, 16),
    "shiver_r": (".C\nC.\n.C\nC.", 26, 16),
    "shiver_l2": (".C\nC.\n.C\nC.", 0, 18),
    "shiver_r2": ("C.\n.C\nC.\n.C", 26, 18),
    "bubble": (
        "..OOOOO.\n"
        ".OWWWWWO\n"
        "OWYAYAWO\n"
        "OWOOOOWO\n"
        "OWWOOWWO\n"
        ".OWWWWO.\n"
        "..OOOO..\n"
        "O.......",
        24, 0,
    ),
}


def mirror_x(x, w=1):
    return int(2 * CX) - x - w


TAILS = {
    "a": ((19, 27), (30, 28), (27, 16)),
    "b": ((19, 27), (29, 29), (28, 17)),
    "down": ((19, 27), (26, 30), (30, 24)),
    "curl": ((20, 27), (29, 27), (27, 19)),
    "wrap": ((24, 25), (24, 28.6), (7, 27)),
}


def draw_tail(cv, variant):
    p0, c, p1 = TAILS[variant]
    n = 16
    pts = []
    for i in range(n + 1):
        t = i / n
        pts.append((
            (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * c[0] + t ** 2 * p1[0],
            (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * c[1] + t ** 2 * p1[1],
        ))
    mask = set()
    for i, (x, y) in enumerate(pts):
        r = 2.3 + 1.2 * min(i, n - i) / (n / 2)
        mask |= ellipse(x, y, r, r)
    inner = paint(cv, mask, P, shadow=D)
    for (x, y) in inner:
        i = min(range(len(pts)), key=lambda k: (pts[k][0] - x - 0.5) ** 2 + (pts[k][1] - y - 0.5) ** 2)
        if i < 4:
            continue
        dark = ((i - 4) // 3) % 2 == 1 or i >= n - 1
        if dark:
            cv.set(x, y, K)
        elif cv.get(x, y) == P:
            cv.set(x, y, L)


def draw(
    head_dy=0,
    body_rx=7.5,
    body_ry=5.5,
    eyes="open",
    mouth="smile",
    ears="up",
    tail="a",
    brows=None,
    blush=False,
    belly_button=False,
    arms="side",
    fx=(),
    dx=0,
):
    cv = Canvas()
    hy = head_dy
    body_cy = 24.5 + (5.5 - body_ry) * 0.6

    if tail != "wrap":
        draw_tail(cv, tail)

    body = ellipse(CX, body_cy, body_rx, body_ry)
    body_in = paint(cv, body, P, shadow=D, light=L, light_box=lambda x, y: x < CX)
    fill(cv, ellipse(CX, body_cy + 1.0, body_rx - 3.0, body_ry - 1.4), B, within=body_in)
    if belly_button:
        cv.set(13, int(body_cy + 2), D)
        cv.set(14, int(body_cy + 2), D)

    for fx_ in (CX - 3.5, CX + 3.5):
        paint(cv, ellipse(fx_, 29.3, 2.6, 1.7), P, shadow=D)
    if arms == "side":
        for ax in (CX - body_rx + 0.8, CX + body_rx - 0.8):
            paint(cv, ellipse(ax, body_cy - 1.0, 1.9, 2.6), P, shadow=D)

    ear = EAR if ears == "up" else EAR_DROOP
    cv.stamp(ear, 3, 0 + hy)
    cv.stamp(ear, mirror_x(3, 9), 0 + hy, mirror=True)

    head = blob(CX, 12.0 + hy, 11.5, 8.6, n=2.5)
    head_in = paint(cv, head, P, shadow=D, light=L, light_box=lambda x, y: x < CX - 2 and y < 10 + hy)
    fill(cv, ellipse(CX, 18.0 + hy, 8.6, 4.4), S, within=head_in)
    for ex in (9.0, 19.0):
        fill(cv, ellipse(ex, 10.2 + hy, 3.4, 1.3), S, within=head_in)
    fill(cv, {(x, y) for x in (13, 14) for y in range(4 + hy, 10 + hy)}, D, within=head_in)
    for ex in (9.0, 19.0):
        fill(cv, ellipse(ex, 13.4 + hy, 4.1, 2.9), K, within=head_in)
    fill(cv, {(x, y) for x in range(12, 16) for y in (12 + hy, 13 + hy)}, K, within=head_in)
    for (tx, ty) in ((2, 15), (2, 17)):
        cv.set(tx + 0, ty + hy, O)
        cv.set(tx + 1, ty + hy, P)
        cv.set(mirror_x(tx), ty + hy, O)
        cv.set(mirror_x(tx + 1), ty + hy, D)

    art = EYES[eyes]
    cv.stamp(art, 7, 12 + hy)
    cv.stamp(art, 17, 12 + hy, mirror=eyes in ("happy", "closed", "squeeze", "blink"))
    if brows == "worried":
        cv.stamp("..OO\nOO..", 7, 9 + hy)
        cv.stamp("..OO\nOO..", 17, 9 + hy, mirror=True)
    elif brows == "tired":
        cv.stamp("OOOO", 7, 10 + hy)
        cv.stamp("OOOO", 17, 10 + hy)

    cv.stamp(MOUTHS[mouth], 11, 15 + hy)
    if blush:
        for x in (5, 6, 21, 22):
            cv.set(x, 17 + hy, A)

    if arms == "hug":
        for ax in (CX - 3.2, CX + 3.2):
            paint(cv, ellipse(ax, 23.0 + max(0, hy - 2), 2.2, 1.8), P, shadow=D)

    if tail == "wrap":
        draw_tail(cv, tail)

    for name in fx:
        art_, x, y = FX[name]
        cv.stamp(art_, x, y)

    return cv.shifted(dx, 0) if dx else cv


def frames():
    thin = dict(body_rx=6.6, body_ry=5.3)
    gaunt = dict(body_rx=6.0, body_ry=5.0)
    fat = dict(body_rx=10.0, body_ry=6.0, belly_button=True)
    return {
        "idle": [
            draw(),
            draw(head_dy=1, tail="b"),
            draw(tail="b"),
            draw(eyes="blink"),
        ],
        "happy": [
            draw(eyes="happy", mouth="open", blush=True, fx=("sparkle_small",)),
            draw(eyes="happy", mouth="open", blush=True, tail="b", head_dy=-1, fx=("sparkle",)),
        ],
        "hungry": [
            draw(**thin, eyes="look_up", mouth="frown", ears="droop", brows="worried"),
            draw(**thin, eyes="look_up", mouth="frown", ears="droop", brows="worried", fx=("bubble",)),
        ],
        "weak": [
            draw(**gaunt, head_dy=2, eyes="tired", mouth="flat", ears="droop", brows="tired", tail="down", fx=("sweat",)),
            draw(**gaunt, head_dy=2, eyes="tired", mouth="flat", ears="droop", brows="tired", tail="down", fx=("sweat_low",)),
        ],
        "critical": [
            draw(**gaunt, head_dy=4, eyes="squeeze", mouth="wavy", ears="droop", tail="curl", fx=("shiver_l", "shiver_r")),
            draw(**gaunt, head_dy=4, eyes="squeeze", mouth="wavy", ears="droop", tail="curl", dx=1, fx=("shiver_l2", "shiver_r2")),
        ],
        "overfed": [
            draw(**fat, eyes="happy", mouth="smile", blush=True),
            draw(**fat, head_dy=1, eyes="tired", mouth="pant", blush=True, fx=("sweat",)),
        ],
        "sleeping": [
            draw(body_rx=9.0, body_ry=4.5, head_dy=6, eyes="closed", mouth="sleep", ears="droop", tail="wrap", arms="none", fx=("zz_small",)),
            draw(body_rx=9.0, body_ry=4.5, head_dy=6, eyes="closed", mouth="sleep", ears="droop", tail="wrap", arms="none", fx=("zz_big",)),
        ],
        "love": [
            draw(eyes="happy", mouth="open", blush=True, fx=("heart",)),
        ],
    }
