"""Canary: parts and poses on a 32x32 grid, axis of symmetry between cols 13|14."""

from pixel import (
    Canvas, O, D, P, L, S, B, K, A, W, M, C, Y,
    ellipse, blob, paint, fill, HEART,
)

PALETTE = {
    O: "#3A2314",  # outline: dark umber
    D: "#E3A21F",  # shadow: deep gold
    P: "#FFD843",  # primary plumage: canary yellow
    L: "#FFF29E",  # highlight: lemon
    S: "#FFE98C",  # secondary: throat
    B: "#FFF4BE",  # belly: pale lemon
    K: "#C77A12",  # feature: wing bars, tail tips
    A: "#F7964F",  # accent: beak, feet, blush
    W: "#FFFFFF",  # eye glints
    M: "#B8323F",  # mouth
    C: "#6FD3F5",  # fx cool: sweat, shiver
    Y: "#FFC247",  # fx warm: sparkle, zzz
}

CX = 14.0

TUFTS = {
    "up": (
        "...OO.\n"
        "..OLPO\n"
        ".OLPO.\n"
        ".OLPDO\n"
        "OLPPDO",
        10, 0,
    ),
    "perk": (
        "....OO\n"
        "..OOLO\n"
        ".OLPO.\n"
        ".OLPDO\n"
        "OLPPDO",
        10, 0,
    ),
    "droop": (
        "......\n"
        "......\n"
        "OOOO..\n"
        "OLPPOO\n"
        ".OPPDO",
        9, 0,
    ),
}

EYES = {
    "open": ".OO.\nOWWO\nOWOO\n.OO.",
    "look_up": "OWWO\nOWOO\n.OO.\n....",
    "blink": "....\n....\nOOOO\n....",
    "happy": "....\n.OO.\nO..O\n....",
    "tired": "....\nOOOO\nOWOO\n.OO.",
    "closed": "....\nO..O\n.OO.\n....",
    "squeeze": "OO..\n..OO\nOO..\n....",
}

BEAKS = {
    "smile": "OOOO\nOAAO\n.OO.",
    "open": "OOOO\nOAAO\nOMMO\nOAAO\n.OO.",
    "frown": "....\n.OO.\nOAAO\n.OO.",
    "flat": "....\n.OO.\nOAAO\n.OO.",
    "wavy": "OOOO\nOAAO\nOMMO\n.OO.",
    "pant": ".OOOO.\nOAAAAO\nOMMMMO\nOMMMMO\nOAAAAO\n.OOOO.",
    "sleep": "....\n.OO.\nOAAO\n.OO.",
}

FOOT = (
    "..OAO..\n"
    "..OAO..\n"
    ".OAAAO.\n"
    "OAOAOAO"
)
FOOT_TUCKED = (
    ".OAAO.\n"
    "OAOOAO"
)

FX = {
    "sparkle": ("..Y..\n..Y..\nYY.YY\n..Y..\n..Y..", 26, 1),
    "heart": (HEART, 25, 1),
    "sparkle_small": ("Y.Y\n.Y.\nY.Y", 27, 2),
    "sweat": (".C.\nCCC\nCWC\n.C.", 26, 3),
    "sweat_low": (".C.\nCCC\nCWC\n.C.", 26, 5),
    "zz_small": ("YYY\n.Y.\nYYY", 27, 8),
    "zz_big": ("YYYY\n..Y.\n.Y..\nYYYY", 25, 3),
    "shiver_l": ("C.\n.C\nC.\n.C", 0, 17),
    "shiver_r": (".C\nC.\n.C\nC.", 27, 17),
    "shiver_l2": (".C\nC.\n.C\nC.", 0, 19),
    "shiver_r2": ("C.\n.C\nC.\n.C", 27, 19),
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

TAILS = {
    "a": ((18, 25), (23, 26), (27.5, 22.5)),
    "b": ((18, 25), (23, 26.5), (28, 24)),
    "down": ((18, 26), (23, 28), (28, 28)),
    "curl": ((18, 25), (23, 25), (25.5, 21)),
    "wrap": ((19, 27), (24, 28.5), (28.5, 27.5)),
}

WINGS = {
    "side": (-0.3, -0.8, 2.5, 3.6),
    "flap": (1.4, -3.6, 2.6, 2.1),
    "droop": (-0.4, 0.2, 2.3, 3.4),
}


def mirror_x(x, w=1):
    return int(2 * CX) - x - w


def draw_tail(cv, variant):
    p0, c, p1 = TAILS[variant]
    n = 12
    pts = []
    for i in range(n + 1):
        t = i / n
        pts.append((
            (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * c[0] + t ** 2 * p1[0],
            (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * c[1] + t ** 2 * p1[1],
        ))
    mask = set()
    for i, (x, y) in enumerate(pts):
        r = 1.9 + 0.9 * i / n
        mask |= ellipse(x, y, r, r)
    inner = paint(cv, mask, P, shadow=D)
    for (x, y) in inner:
        i = min(range(len(pts)), key=lambda k: (pts[k][0] - x - 0.5) ** 2 + (pts[k][1] - y - 0.5) ** 2)
        if i >= n - 3:
            cv.set(x, y, K)
        elif i >= n - 7 and cv.get(x, y) == P:
            cv.set(x, y, L)
    ex, ey = pts[-1]
    dx_, dy_ = ex - pts[-3][0], ey - pts[-3][1]
    norm = (dx_ * dx_ + dy_ * dy_) ** 0.5
    nx, ny = int(round(ex + dx_ / norm * 2.2 - 0.5)), int(round(ey + dy_ / norm * 2.2 - 0.5))
    if cv.get(nx, ny) == O:
        cv.set(nx, ny, 0)
        cv.set(int(round(nx - dx_ / norm - 0.0)), int(round(ny - dy_ / norm)), O)


def draw_wing(cv, side, body_cy, body_rx, pose):
    ox, oy, rx, ry = WINGS[pose]
    cx = CX + side * (body_rx - 0.4 + ox)
    cy = body_cy + oy
    if pose == "flap":
        mask = ellipse(cx, cy, rx, ry) | ellipse(cx + side * 1.6, cy - 0.6, rx * 0.6, ry * 0.6)
    else:
        mask = ellipse(cx, cy - 0.6, rx, ry * 0.75) | ellipse(cx + side * 0.9, cy + 1.9, rx * 0.6, ry * 0.5)
    inner = paint(cv, mask, P, shadow=D)
    for (x, y) in inner:
        if pose == "flap":
            tip = (x + 0.5 - cx) * side > 1.0
            bar = int(x + 0.5 - cx) * side == 0
        else:
            tip = y + 0.5 > cy + ry - 1.6
            bar = int(y - cy) == 0
        if tip:
            cv.set(x, y, K)
        elif bar:
            cv.set(x, y, D)


def draw(
    head_dy=0,
    body_rx=7.2,
    body_ry=5.5,
    eyes="open",
    beak="smile",
    tuft="up",
    tail="a",
    brows=None,
    blush=True,
    belly_button=False,
    wings="side",
    feet="stand",
    fx=(),
    dx=0,
):
    cv = Canvas()
    hy = head_dy
    if feet == "stand":
        body_cy = 23.0 + (5.5 - body_ry) * 0.6
    else:
        body_cy = 25.5 + (4.5 - body_ry) * 0.6

    if tail != "wrap":
        draw_tail(cv, tail)

    body = ellipse(CX, body_cy, body_rx, body_ry)
    body_in = paint(cv, body, P, shadow=D, light=L, light_box=lambda x, y: x < CX)
    fill(cv, ellipse(CX, body_cy + 1.2, body_rx - 3.4, body_ry - 1.6), B, within=body_in)
    if belly_button:
        cv.set(13, int(body_cy + 2), D)
        cv.set(14, int(body_cy + 2), D)

    if feet == "stand":
        cv.stamp(FOOT, 6, 27)
        cv.stamp(FOOT, mirror_x(6, 7), 27, mirror=True)
    else:
        cv.stamp(FOOT_TUCKED, 7, 29)
        cv.stamp(FOOT_TUCKED, mirror_x(7, 6), 29, mirror=True)

    if wings != "none":
        for side in (-1, 1):
            draw_wing(cv, side, body_cy, body_rx, wings)

    art, tx, ty = TUFTS[tuft]
    cv.stamp(art, tx, ty + hy)

    head = blob(CX, 11.8 + hy, 10.6, 8.4, n=2.3)
    head_in = paint(cv, head, P, shadow=D, light=L, light_box=lambda x, y: x < CX - 2 and y < 10 + hy)
    fill(cv, ellipse(CX, 18.4 + hy, 6.0, 2.4), S, within=head_in)

    art = EYES[eyes]
    cv.stamp(art, 7, 10 + hy)
    cv.stamp(art, 17, 10 + hy, mirror=eyes in ("happy", "closed", "squeeze", "blink"))
    if brows == "worried":
        cv.stamp("..OO\nOO..", 7, 7 + hy)
        cv.stamp("..OO\nOO..", 17, 7 + hy, mirror=True)
    elif brows == "tired":
        cv.stamp("OOOO", 7, 9 + hy)
        cv.stamp("OOOO", 17, 9 + hy)

    art = BEAKS[beak]
    cv.stamp(art, 14 - len(art.split("\n")[0]) // 2, 13 + hy)
    if blush:
        for x in (5, 6, 21, 22):
            cv.set(x, 15 + hy, A)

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
    sleep = dict(body_rx=9.5, body_ry=4.5, head_dy=6, eyes="closed", beak="sleep", tuft="droop",
                 tail="wrap", wings="none", feet="tucked", blush=False)
    return {
        "idle": [
            draw(),
            draw(head_dy=1, tail="b"),
            draw(tail="b"),
            draw(eyes="blink"),
        ],
        "happy": [
            draw(eyes="happy", beak="open", tuft="perk", wings="flap", fx=("sparkle_small",)),
            draw(eyes="happy", beak="open", tuft="perk", wings="side", tail="b", head_dy=-1, fx=("sparkle",)),
        ],
        "hungry": [
            draw(**thin, eyes="look_up", beak="frown", tuft="droop", brows="worried", wings="droop", blush=False),
            draw(**thin, eyes="look_up", beak="frown", tuft="droop", brows="worried", wings="droop", blush=False, fx=("bubble",)),
        ],
        "weak": [
            draw(**gaunt, head_dy=2, eyes="tired", beak="flat", tuft="droop", brows="tired", wings="droop", tail="down", blush=False, fx=("sweat",)),
            draw(**gaunt, head_dy=2, eyes="tired", beak="flat", tuft="droop", brows="tired", wings="droop", tail="down", blush=False, fx=("sweat_low",)),
        ],
        "critical": [
            draw(**gaunt, head_dy=4, eyes="squeeze", beak="wavy", tuft="droop", wings="droop", tail="curl", blush=False, fx=("shiver_l", "shiver_r")),
            draw(**gaunt, head_dy=4, eyes="squeeze", beak="wavy", tuft="droop", wings="droop", tail="curl", blush=False, dx=1, fx=("shiver_l2", "shiver_r2")),
        ],
        "overfed": [
            draw(**fat, eyes="happy", beak="smile"),
            draw(**fat, head_dy=1, eyes="tired", beak="pant", fx=("sweat",)),
        ],
        "sleeping": [
            draw(**sleep, fx=("zz_small",)),
            draw(**sleep, fx=("zz_big",)),
        ],
        "love": [
            draw(eyes="happy", beak="open", tuft="perk", wings="flap", fx=("heart",)),
        ],
    }
