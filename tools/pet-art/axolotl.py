"""Axolotl: parts and poses on a 32x32 grid, axis of symmetry between cols 13|14."""

import math

from pixel import (
    Canvas, O, D, P, L, S, B, K, A, W, M, C, Y,
    ellipse, blob, paint, fill, HEART,
)

PALETTE = {
    O: "#2B1235",  # outline: deep plum-navy
    D: "#E07D98",  # shadow: dark pink
    P: "#F8AFC0",  # primary body: pink
    L: "#FFDCE5",  # highlight: light pink
    S: "#FAC9AE",  # secondary: peach
    B: "#FFEEDB",  # belly: cream
    K: "#D02A6E",  # gill spine: deep magenta
    A: "#FF6597",  # gills, fin, blush: coral pink
    W: "#FFFFFF",  # eye glints
    M: "#A3204D",  # mouth
    C: "#6FD3F5",  # fx cool: sweat, shiver
    Y: "#FFC247",  # fx warm: sparkle, zzz
}

CX = 14.0

EYES = {
    "open": ".OO.\nOWWO\nOWOO\n.OO.",
    "look_up": "OWWO\nOWOO\n.OO.\n....",
    "blink": "....\n....\nOOOO\n....",
    "happy": "....\n.OO.\nO..O\n....",
    "tired": "....\nOOOO\nOWOO\n.OO.",
    "closed": "....\nO..O\n.OO.\n....",
    "squeeze": "OO..\n..OO\nOO..\n....",
}

MOUTHS = {
    "smile": "O......O\n.OOOOOO.",
    "open": "O......O\n.OOOOOO.\n..OMMO..\n...OO...",
    "frown": "........\n..OOOO..\n.O....O.",
    "flat": "........\n..OOOO..",
    "wavy": "........\n.O.OO.O.\nO.O..O.O",
    "pant": "........\n..OOOO..\n.OMMMMO.\n.OAAAAO.\n..OOOO..",
    "sleep": "........\n...OO...",
}

FX = {
    "sparkle": ("..Y..\n..Y..\nYY.YY\n..Y..\n..Y..", 27, 0),
    "heart": (HEART, 25, 1),
    "sparkle_small": ("Y.Y\n.Y.\nY.Y", 28, 1),
    "sweat": (".C.\nCCC\nCWC\n.C.", 28, 1),
    "sweat_low": (".C.\nCCC\nCWC\n.C.", 28, 3),
    "zz_small": ("YYY\n.Y.\nYYY", 27, 6),
    "zz_big": ("YYYY\n..Y.\n.Y..\nYYYY", 26, 1),
    "shiver_l": ("C.\n.C\nC.\n.C", 0, 20),
    "shiver_r": (".C\nC.\n.C\nC.", 26, 20),
    "shiver_l2": (".C\nC.\n.C\nC.", 0, 22),
    "shiver_r2": ("C.\n.C\nC.\n.C", 26, 22),
    "bubble": (
        ".OOOOO.\n"
        "OWWWWWO\n"
        "OYAYAWO\n"
        "OOOOOOO\n"
        "OWOOOWO\n"
        ".OWWWO.\n"
        "O.OOO..",
        25, 0,
    ),
}

GILL_ANGLES = {
    "normal": (-140, -172, 155),
    "perk": (-118, -150, 178),
    "droop": (-178, 158, 128),
    "relaxed": (-165, 172, 145),
}
GILL_ROOTS = ((7.0, 6.5), (5.6, 9.5), (5.4, 12.6))
GILL_LEN = (6.8, 6.2, 5.6)


def mirror_x(x, w=1):
    return int(2 * CX) - x - w


def draw_gills(cv, variant, hy):
    for side in (1, -1):
        for (rx, ry), ang, ln in zip(GILL_ROOTS, GILL_ANGLES[variant], GILL_LEN):
            a = math.radians(ang)
            dx, dy = math.cos(a), math.sin(a)
            nx, ny = -dy, dx
            pts = [(rx + dx * t, ry + hy + dy * t) for t in [i * ln / 8 for i in range(9)]]
            nubs = []
            for i in (3, 5, 7):
                x, y = pts[i]
                nubs.append((x + nx * 1.6, y + ny * 1.6))
                nubs.append((x - nx * 1.6, y - ny * 1.6))
            if side == -1:
                pts = [(2 * CX - x, y) for (x, y) in pts]
                nubs = [(2 * CX - x, y) for (x, y) in nubs]
            mask = set()
            for i, (x, y) in enumerate(pts):
                r = 1.35 if i < 7 else 1.1
                mask |= ellipse(x, y, r, r)
            for (x, y) in nubs:
                mask |= ellipse(x, y, 0.75, 0.75)
            inner = paint(cv, mask, A)
            for (x, y) in pts[1:-1]:
                p = (int(x), int(y))
                if p in inner:
                    cv.set(*p, K)


def draw_tail(cv, variant, body_rx):
    base_x = CX + body_rx - 2.0
    tips = {"up": (28.0, 19.5), "down": (29.5, 27.0), "curl": (26.0, 21.5), "wag": (28.5, 21.0)}
    tx, ty = tips[variant]
    pts = []
    n = 12
    for i in range(n + 1):
        t = i / n
        cx_, cy_ = (base_x + 5, 28.0)
        x = (1 - t) ** 2 * base_x + 2 * (1 - t) * t * cx_ + t ** 2 * tx
        y = (1 - t) ** 2 * 26.5 + 2 * (1 - t) * t * cy_ + t ** 2 * ty
        pts.append((x, y))
    mask = set()
    for i, (x, y) in enumerate(pts):
        r = 3.4 - 1.8 * i / n
        mask |= ellipse(x, y, r, r)
    inner = paint(cv, mask, P, shadow=D)
    for (x, y) in inner:
        if x > base_x + 1 and ((x, y - 1) not in inner or (x, y - 2) not in inner):
            cv.set(x, y, A)


def draw(
    head_dy=0,
    body_rx=6.5,
    body_ry=5.5,
    eyes="open",
    mouth="smile",
    gills="normal",
    tail="up",
    brows=None,
    blush=True,
    belly_button=False,
    arms="side",
    fx=(),
    dx=0,
):
    cv = Canvas()
    hy = head_dy
    body_cy = 24.5 + (5.5 - body_ry) * 0.6

    draw_tail(cv, tail, body_rx)

    body = ellipse(CX, body_cy, body_rx, body_ry)
    body_in = paint(cv, body, P, shadow=D, light=L, light_box=lambda x, y: x < CX)
    fill(cv, ellipse(CX, body_cy + 1.0, body_rx - 2.6, body_ry - 1.4), B, within=body_in)
    if belly_button:
        cv.set(13, int(body_cy + 2), D)
        cv.set(14, int(body_cy + 2), D)

    for fx_ in (CX - 3.5, CX + 3.5):
        paint(cv, ellipse(fx_, 29.3, 2.4, 1.7), P, shadow=D)
    if arms == "side":
        for ax in (CX - body_rx + 0.6, CX + body_rx - 0.6):
            paint(cv, ellipse(ax, body_cy - 0.5, 1.8, 2.5), P, shadow=D)

    draw_gills(cv, gills, hy)

    head = blob(CX, 12.0 + hy, 10.0, 7.8, n=2.2)
    head_in = paint(cv, head, P, shadow=D, light=L, light_box=lambda x, y: x < CX - 2 and y < 10 + hy)
    fill(cv, ellipse(CX, 18.2 + hy, 6.5, 2.6), S, within=head_in)

    art = EYES[eyes]
    cv.stamp(art, 7, 11 + hy)
    cv.stamp(art, 17, 11 + hy, mirror=eyes in ("happy", "closed", "squeeze", "blink"))
    if brows == "worried":
        cv.stamp("..OO\nOO..", 7, 8 + hy)
        cv.stamp("..OO\nOO..", 17, 8 + hy, mirror=True)
    elif brows == "tired":
        cv.stamp("OOOO", 7, 10 + hy)
        cv.stamp("OOOO", 17, 10 + hy)

    cv.stamp(MOUTHS[mouth], 10, 15 + hy)
    if blush:
        for x in (5, 6, 21, 22):
            cv.set(x, 15 + hy, A)

    for name in fx:
        art_, x, y = FX[name]
        cv.stamp(art_, x, y)

    return cv.shifted(dx, 0) if dx else cv


def frames():
    thin = dict(body_rx=5.8, body_ry=5.3)
    gaunt = dict(body_rx=5.3, body_ry=5.0)
    fat = dict(body_rx=9.5, body_ry=6.0, belly_button=True)
    return {
        "idle": [
            draw(),
            draw(head_dy=1, gills="relaxed", tail="wag"),
            draw(tail="wag"),
            draw(eyes="blink"),
        ],
        "happy": [
            draw(eyes="happy", mouth="open", gills="perk", fx=("sparkle_small",)),
            draw(eyes="happy", mouth="open", gills="perk", head_dy=-1, tail="wag", fx=("sparkle",)),
        ],
        "hungry": [
            draw(**thin, eyes="look_up", mouth="frown", gills="droop", brows="worried", blush=False),
            draw(**thin, eyes="look_up", mouth="frown", gills="droop", brows="worried", blush=False, fx=("bubble",)),
        ],
        "weak": [
            draw(**gaunt, head_dy=2, eyes="tired", mouth="flat", gills="droop", brows="tired", tail="down", blush=False, fx=("sweat",)),
            draw(**gaunt, head_dy=2, eyes="tired", mouth="flat", gills="droop", brows="tired", tail="down", blush=False, fx=("sweat_low",)),
        ],
        "critical": [
            draw(**gaunt, head_dy=4, eyes="squeeze", mouth="wavy", gills="droop", tail="curl", blush=False, fx=("shiver_l", "shiver_r")),
            draw(**gaunt, head_dy=4, eyes="squeeze", mouth="wavy", gills="droop", tail="curl", blush=False, dx=1, fx=("shiver_l2", "shiver_r2")),
        ],
        "overfed": [
            draw(**fat, eyes="happy", mouth="smile"),
            draw(**fat, head_dy=1, eyes="tired", mouth="pant", gills="relaxed", fx=("sweat",)),
        ],
        "sleeping": [
            draw(body_rx=8.5, body_ry=4.5, head_dy=5, eyes="closed", mouth="sleep", gills="relaxed", tail="curl", arms="none", fx=("zz_small",)),
            draw(body_rx=8.5, body_ry=4.5, head_dy=5, eyes="closed", mouth="sleep", gills="relaxed", tail="curl", arms="none", fx=("zz_big",)),
        ],
        "love": [
            draw(eyes="happy", mouth="open", gills="perk", fx=("heart",)),
        ],
    }
