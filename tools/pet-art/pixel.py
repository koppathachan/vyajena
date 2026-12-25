"""Indexed 32x32 canvas, shape masks, auto-outline/shading and a PNG writer.

No third-party dependencies: PNGs are written with zlib only.
"""

import struct
import zlib

SIZE = 32

# Logical palette slots, shared by every species so effects and tests can
# rely on the same index meaning everywhere. The char is the sheet glyph.
SLOTS = [
    (0, ".", "transparent"),
    (1, "O", "outline"),
    (2, "D", "shadow"),
    (3, "P", "primary"),
    (4, "L", "highlight"),
    (5, "S", "secondary"),
    (6, "B", "belly"),
    (7, "K", "feature"),
    (8, "A", "accent"),
    (9, "W", "white"),
    (10, "M", "mouth"),
    (11, "C", "fx-cool"),
    (12, "Y", "fx-warm"),
]
GLYPH = {i: g for i, g, _ in SLOTS}
INDEX = {g: i for i, g, _ in SLOTS}

T, O, D, P, L, S, B, K, A, W, M, C, Y = range(13)

# The love reaction's heart, the same for every species (change `pet-reactions`).
HEART = ".OO.OO.\nOMMOMMO\nOMWMMMO\nOMMMMMO\n.OMMMO.\n..OMO..\n...O..."


class Canvas:
    def __init__(self):
        self.px = [[T] * SIZE for _ in range(SIZE)]

    def get(self, x, y):
        if 0 <= x < SIZE and 0 <= y < SIZE:
            return self.px[y][x]
        return T

    def set(self, x, y, v):
        if 0 <= x < SIZE and 0 <= y < SIZE:
            self.px[y][x] = v

    def copy(self):
        c = Canvas()
        c.px = [row[:] for row in self.px]
        return c

    def shifted(self, dx, dy):
        c = Canvas()
        for y in range(SIZE):
            for x in range(SIZE):
                v = self.get(x - dx, y - dy)
                if v:
                    c.set(x, y, v)
        return c

    def stamp(self, art, x0, y0, mirror=False):
        """Paint an ASCII stamp; '.' is see-through, '_' erases to transparent."""
        rows = [r for r in art.strip("\n").split("\n")]
        for dy, row in enumerate(rows):
            row = row.strip()
            if mirror:
                row = row[::-1]
            for dx, ch in enumerate(row):
                if ch == ".":
                    continue
                self.set(x0 + dx, y0 + dy, T if ch == "_" else INDEX[ch])

    def overlay(self, other):
        for y in range(SIZE):
            for x in range(SIZE):
                if other.px[y][x]:
                    self.px[y][x] = other.px[y][x]

    def text(self):
        return "\n".join("".join(GLYPH[v] for v in row) for row in self.px)


def ellipse(cx, cy, rx, ry):
    return {
        (x, y)
        for y in range(SIZE)
        for x in range(SIZE)
        if ((x + 0.5 - cx) / rx) ** 2 + ((y + 0.5 - cy) / ry) ** 2 <= 1.0
    }


def blob(cx, cy, rx, ry, n=2.6):
    """Superellipse: squarer than an ellipse, for chibi heads."""
    return {
        (x, y)
        for y in range(SIZE)
        for x in range(SIZE)
        if abs((x + 0.5 - cx) / rx) ** n + abs((y + 0.5 - cy) / ry) ** n <= 1.0
    }


def capsule(points, r):
    """Union of discs along a polyline of (x, y) centres."""
    m = set()
    for (cx, cy) in points:
        m |= ellipse(cx, cy, r, r)
    return m


def border(mask):
    return {
        (x, y)
        for (x, y) in mask
        if any((x + dx, y + dy) not in mask for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
    }


def paint(canvas, mask, fill, shadow=None, light=None, outline=True, light_box=None):
    """Fill a mask with a 1px outline ring, a bottom/right shadow rim and a
    top-left highlight rim. light_box limits where highlights may fall."""
    ring = border(mask) if outline else set()
    inner = mask - ring
    for (x, y) in mask:
        if (x, y) in ring:
            canvas.set(x, y, O)
            continue
        v = fill
        if shadow is not None and ((x, y + 1) not in inner or (x + 1, y + 1) not in inner and (x + 1, y) not in inner):
            v = shadow
        elif light is not None and (x - 1, y - 1) not in inner and (x, y - 1) not in inner:
            if light_box is None or light_box(x, y):
                v = light
        canvas.set(x, y, v)
    return inner


def fill(canvas, mask, value, within=None):
    for (x, y) in mask:
        if within is None or (x, y) in within:
            canvas.set(x, y, value)


def write_png(path, rgba_rows):
    h = len(rgba_rows)
    w = len(rgba_rows[0]) // 4
    raw = b"".join(b"\x00" + bytes(r) for r in rgba_rows)

    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 9)))
        f.write(chunk(b"IEND", b""))


def hex_rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def render_rows(frames, palette, scale, cols, gap=1, bg=None, pad=1):
    """frames: list of Canvas (None = empty cell). Returns RGBA rows."""
    rows_n = (len(frames) + cols - 1) // cols
    cell = SIZE + gap
    W = (cols * cell - gap + 2 * pad) * scale
    H = (rows_n * cell - gap + 2 * pad) * scale
    bgc = (*hex_rgb(bg), 255) if bg else (0, 0, 0, 0)
    img = [list(bgc) * W for _ in range(H)]
    for i, fr in enumerate(frames):
        if fr is None:
            continue
        ox = (pad + (i % cols) * cell) * scale
        oy = (pad + (i // cols) * cell) * scale
        for y in range(SIZE):
            for x in range(SIZE):
                v = fr.px[y][x]
                if not v:
                    continue
                r, g, b = hex_rgb(palette[v])
                for sy in range(scale):
                    row = img[oy + y * scale + sy]
                    for sx in range(scale):
                        p = (ox + x * scale + sx) * 4
                        row[p : p + 4] = [r, g, b, 255]
    return img
