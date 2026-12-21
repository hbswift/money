#!/usr/bin/env python3
"""Money's app icon: the artwork in Money.png, at every size macOS asks for, in an .icns.

    python3 -I packaging/icon/make_icon.py OUT_DIR

writes OUT_DIR/Money.icns and OUT_DIR/icon_<size>.png for each size. Standard library only (the
build container has no imaging library), deterministic: the same artwork always gives the same
bytes.

Money.png beside this script is the owner's artwork ("Fold", December 2026): a white
folded-ribbon "M" on the app's blue gradient (#3292FF to #045BE4), 1254 pixels square, on a
transparent ground (1200×1200 opaque rounded square inside). The script keeps the "M" and the
blue gradient and gives the icon the outline macOS expects:

- **The outline is Apple's icon shape, exactly, and fully opaque inside.** macOS 26 draws an
  icon from an .icns as it is only when it is an opaque rounded square on Apple's grid: 824
  points of a 1024 canvas, centred, with the system's continuous corner (radius 185.4). An
  icon that isn't is shrunk onto a light plate in the Dock (as the first Mac build showed).
  So the script cuts the shape itself (`mask`) and makes every pixel inside it opaque.
- The artwork's square is found by its opacity, centred, and put a little larger than that
  shape (`COVER`), so any difference in corner radius or soft rim along its edge falls outside
  the cut and the blue gradient runs to the icon's edge everywhere. Where the artwork is not
  quite opaque it is laid over its own ground colour. The script stops if the artwork doesn't
  cover the shape.
- 1024 pixels is resampled from the artwork by area (each pixel the average of what it
  covers, colours weighted by opacity), and each smaller size is the average of the one twice
  its size.

Nothing is drawn outside the shape (no shadow: macOS 26 adds its own to every icon).

To change the icon, replace Money.png (8-bit RGBA, not interlaced, the shape opaque on a
transparent ground) and run this.
"""

import math
import os
import struct
import sys
import zlib

SOURCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "Money.png")
CANVAS = 1024
BODY = 824  # the icon shape's side on the 1024 grid
RADIUS = 185.4  # its corner radius on that grid (Apple's macOS icon template)
COVER = 1.06  # the artwork's square is this much larger than the shape, so its rounder corners and rim are cut off
SPECKLE = 8  # opacity at or below this is treated as none
SOLID = 128  # opacity above this is the shape, when measuring it
COVERED = 240  # the artwork must be at least this opaque everywhere inside the shape
ROWS = 8  # sub-rows per pixel when working out how much of a pixel the shape covers


def fail(why):
    raise SystemExit(f"make_icon.py: {SOURCE}: {why}")


def decode(path):
    """The PNG's rows, each a bytearray of RGBA. Only what the artwork is: 8-bit RGBA, not interlaced."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        fail("not a PNG")
    pos, header, packed = 8, None, []
    while pos + 8 <= len(data):
        length, kind = struct.unpack(">I4s", data[pos : pos + 8])
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            packed.append(body)
    if header is None:
        fail("no header")
    width, height, depth, colour, _, _, interlace = header
    if (depth, colour, interlace) != (8, 6, 0):
        fail("expected 8-bit RGBA, not interlaced")
    stride = width * 4
    raw = zlib.decompress(b"".join(packed))
    if len(raw) != height * (stride + 1):
        fail("the pixel data is not the size the header says")
    rows, prev = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1 : start + 1 + stride])
        if kind == 1:
            for i in range(4, stride):
                line[i] = (line[i] + line[i - 4]) & 255
        elif kind == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif kind == 3:
            for i in range(stride):
                line[i] = (line[i] + (((line[i - 4] if i >= 4 else 0) + prev[i]) >> 1)) & 255
        elif kind == 4:
            for i in range(stride):
                a, b, c = (line[i - 4] if i >= 4 else 0), prev[i], (prev[i - 4] if i >= 4 else 0)
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        elif kind != 0:
            fail(f"unknown row filter {kind}")
        rows.append(line)
        prev = line
    return width, height, rows


def bounds(width, height, rows):
    """The shape's box (x0, y0, x1, y1), ends exclusive: the pixels more opaque than SOLID."""
    xs, ys = [], []
    for y, row in enumerate(rows):
        alpha = row[3::4]
        hit = [x for x in (next((x for x in range(width) if alpha[x] > SOLID), None),) if x is not None]
        if hit:
            last = next(x for x in range(width - 1, -1, -1) if alpha[x] > SOLID)
            xs += [hit[0], last]
            ys.append(y)
    if not ys:
        fail("nothing opaque in it")
    return min(xs), ys[0], max(xs) + 1, ys[-1] + 1


def taps(count, start, span, limit):
    """For each of `count` output pixels over [start, start + span): the source pixels it covers
    and how much of it each is. Every output gets the same number of taps (padded with zeros)."""
    step, out, most = span / count, [], 0
    for i in range(count):
        a, b = start + i * step, start + (i + 1) * step
        row = []
        for j in range(math.floor(a), math.ceil(b)):
            share = (min(b, j + 1) - max(a, j)) / step
            if share > 0 and 0 <= j < limit:
                row.append((j, share))
        out.append(row)
        most = max(most, len(row))
    return [row + [(0, 0.0)] * (most - len(row)) for row in out], most


def blend(lists, weights):
    """Σ list × weight, item by item."""
    if len(lists) == 1:
        return [a * weights[0] for a in lists[0]]
    if len(lists) == 2:
        (a, b), (u, v) = lists, weights
        return [x * u + y * v for x, y in zip(a, b)]
    if len(lists) == 3:
        (a, b, c), (u, v, w) = lists, weights
        return [x * u + y * v + z * w for x, y, z in zip(a, b, c)]
    return [sum(x * w for x, w in zip(items, weights)) for items in zip(*lists)]


def corner():
    """Apple's continuous corner (the curve of a system rounded rectangle, three cubic
    segments), as points (u, v) in pixels: `v` down from the shape's top edge, the shape
    starts `u` in from its left edge. From (1.53 radii, 0) on the top edge to (0, 1.53 radii)
    on the left one."""
    curves = [
        ((1.528665, 0.0), (1.08849296, 0.0), (0.86840694, 0.0), (0.63149379, 0.07491139)),
        ((0.63149379, 0.07491139), (0.37282383, 0.16905956), (0.16905956, 0.37282383), (0.07491139, 0.63149379)),
        ((0.07491139, 0.63149379), (0.0, 0.86840694), (0.0, 1.08849296), (0.0, 1.52866498)),
    ]
    points, steps = [], 256
    for p0, p1, p2, p3 in curves:
        for i in range(steps + 1):
            t = i / steps
            m = 1 - t
            points.append(tuple((m * m * m * a + 3 * m * m * t * b + 3 * m * t * t * c + t * t * t * d) * RADIUS for a, b, c, d in zip(p0, p1, p2, p3)))
    return points


def mask():
    """How much of each pixel of the 1024 canvas Apple's icon shape covers (0 to 1), as rows.
    The shape is convex and the same in all four corners: on each sub-row it is one span, whose
    overlap with each pixel is exact."""
    points = corner()
    edge = (CANVAS - BODY) / 2
    reach = points[-1][1]  # how far down an edge the corner runs

    def inset(v):  # how far in from the side the shape starts, `v` from the top or bottom edge
        if v >= reach:
            return 0.0
        for (u0, v0), (u1, v1) in zip(points, points[1:]):
            if v0 <= v <= v1 and v1 > v0:
                return u0 + (u1 - u0) * (v - v0) / (v1 - v0)
        return points[0][0]

    out = []
    for y in range(CANVAS):
        line = [0.0] * CANVAS
        for k in range(ROWS):
            v = y + (k + 0.5) / ROWS - edge
            v = min(v, BODY - v)
            if v <= 0:
                continue
            left = edge + inset(v)
            right = CANVAS - left
            first, last = int(left), min(CANVAS - 1, int(right))
            for x in range(first, last + 1):
                line[x] += max(0.0, min(right, x + 1) - max(left, x))
        out.append([1.0 if c > ROWS - 1e-9 else c / ROWS for c in line])
    return out


def ground(width, height, rows, box):
    """The artwork's ground colour: the middle (median) colour of a band just inside its
    square's left and right edges, level with its middle, where there is no letter."""
    x0, y0, x1, y1 = box
    side = x1 - x0
    reds, greens, blues = [], [], []
    for y in range(y0 + (y1 - y0) * 2 // 5, y0 + (y1 - y0) * 3 // 5):
        row = rows[y]
        for x in list(range(x0 + side // 25, x0 + side // 12)) + list(range(x1 - side // 12, x1 - side // 25)):
            reds.append(row[x * 4])
            greens.append(row[x * 4 + 1])
            blues.append(row[x * 4 + 2])
    return tuple(sorted(c)[len(c) // 2] for c in (reds, greens, blues))


def placed(width, height, rows):
    """The icon on the 1024 grid: four planes (red, green, blue each times opacity, and
    opacity), each a list of rows of floats. The artwork, a little larger than Apple's shape,
    laid over its own ground colour and cut to that shape."""
    box = bounds(width, height, rows)
    x0, y0, x1, y1 = box
    base = ground(width, height, rows, box)
    side = max(x1 - x0, y1 - y0) * CANVAS / (BODY * COVER)  # how much of the artwork the canvas shows
    left, top = (x0 + x1) / 2 - side / 2, (y0 + y1) / 2 - side / 2
    across, n_across = taps(CANVAS, left, side, width)
    down, _ = taps(CANVAS, top, side, height)
    columns = [[t[k][0] for t in across] for k in range(n_across)]
    shares = [[t[k][1] for t in across] for k in range(n_across)]

    def squeezed(y):  # one source row, premultiplied, resampled across
        row = rows[y]
        alpha = [a if a > SPECKLE else 0 for a in row[3::4]]
        planes = [[c * a for c, a in zip(row[k::4], alpha)] for k in range(3)] + [alpha]
        out = []
        for plane in planes:
            line = [0.0] * CANVAS
            for cols, share in zip(columns, shares):
                line = [acc + plane[j] * s for acc, j, s in zip(line, cols, share)]
            out.append(line)
        return out

    cache, planes, thinnest = {}, [[], [], [], []], 255.0
    for row, cover in zip(down, mask()):
        used = [(j, s) for j, s in row if s > 0]
        for j, _ in used:
            if j not in cache:
                cache[j] = squeezed(j)
        for j in [j for j in cache if j < min((j for j, _ in used), default=0)]:
            del cache[j]
        art = [blend([cache[j][k] for j, _ in used], [s for _, s in used]) if used else [0.0] * CANVAS for k in range(4)]
        opacity = art[3]
        thinnest = min([thinnest] + [a for a, c in zip(opacity, cover) if c > 0])
        # Over the ground colour (opaque from here on), then cut to the shape.
        for k in range(3):
            planes[k].append([(p + base[k] * (255.0 - a)) * c for p, a, c in zip(art[k], opacity, cover)])
        planes[3].append([255.0 * c for c in cover])
    if thinnest < COVERED:
        fail(f"its square doesn't cover the icon shape (opacity {thinnest:.0f} somewhere inside it): raise COVER")
    return planes


def halved(planes):
    """Each pixel the average of the four it replaces."""
    out = []
    for plane in planes:
        rows = []
        for y in range(0, len(plane), 2):
            a, b = plane[y], plane[y + 1]
            rows.append([(a[x] + a[x + 1] + b[x] + b[x + 1]) / 4 for x in range(0, len(a), 2)])
        out.append(rows)
    return out


def pixels(planes):
    """The planes as rows of RGBA bytes."""
    red, green, blue, alpha = planes
    rows = []
    for r, g, b, a in zip(red, green, blue, alpha):
        row = bytearray()
        for pr, pg, pb, pa in zip(r, g, b, a):
            if pa <= 0:
                row += b"\x00\x00\x00\x00"
            else:
                row += bytes(min(255, int(v + 0.5)) for v in (pr / pa, pg / pa, pb / pa, pa))
        rows.append(bytes(row))
    return rows


def png(size, rows):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    raw = b"".join(b"\x00" + r for r in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def packed(channel):
    """One channel of an ARGB entry, run-length packed the way .icns does it: a lead byte N
    below 0x80 is followed by N + 1 bytes as they are; one from 0x80 up by a single byte,
    repeated N - 0x80 + 3 times."""
    out, i, n = bytearray(), 0, len(channel)
    while i < n:
        run = 1
        while i + run < n and run < 130 and channel[i + run] == channel[i]:
            run += 1
        if run >= 3:
            out += bytes((0x80 + run - 3, channel[i]))
            i += run
            continue
        start = i
        while i < n and i - start < 128:
            if i + 2 < n and channel[i] == channel[i + 1] == channel[i + 2]:
                break
            i += 1
        out.append(i - start - 1)
        out += channel[start:i]
    return bytes(out)


def argb(rows):
    """The pixels as an .icns ARGB entry: the four letters, then the opacity, red, green and
    blue of every pixel, each channel whole and packed by itself."""
    flat = b"".join(rows)
    return b"ARGB" + b"".join(packed(flat[k::4]) for k in (3, 0, 1, 2))


# The .icns entries: (type, pixel size, PNG or ARGB). The @2x types share pixel sizes with
# the 1x ones. **16 and 32 pixels at 1x are ARGB, never PNG**: macOS (10.15.7 on) draws a
# PNG in the small 1x entries ('icp4', 'icp5', and 'ic04', 'ic05' alike) as coloured noise
# when the file is an app's icon, though the same file looks right by itself. The first Mac
# build had PNGs in 'icp4' and 'icp5', and the Touch ID sheet's badge was that noise. ARGB
# needs macOS 11; the app needs 13. There is no 'icp6': it is 48 pixels, which macOS doesn't
# ask an app for.
ICNS_TYPES = [
    (b"ic04", 16, argb), (b"ic05", 32, argb), (b"ic11", 32, None), (b"ic12", 64, None),
    (b"ic07", 128, None), (b"ic13", 256, None), (b"ic08", 256, None), (b"ic14", 512, None),
    (b"ic09", 512, None), (b"ic10", 1024, None),
]


def icns(pngs, rows):
    """The file: each entry its type, its length (the eight bytes of type and length
    included) and its data."""
    entries = [(kind, form(rows[size]) if form else pngs[size]) for kind, size, form in ICNS_TYPES]
    body = b"".join(kind + struct.pack(">I", 8 + len(data)) + data for kind, data in entries)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: make_icon.py OUT_DIR")
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    planes, size, pngs, rows = placed(*decode(SOURCE)), CANVAS, {}, {}
    smallest = min(s for _, s, _ in ICNS_TYPES)
    while size >= smallest:
        rows[size] = pixels(planes)
        pngs[size] = png(size, rows[size])
        with open(os.path.join(out, f"icon_{size}.png"), "wb") as f:
            f.write(pngs[size])
        if size > smallest:
            planes = halved(planes)
        size //= 2
    with open(os.path.join(out, "Money.icns"), "wb") as f:
        f.write(icns(pngs, rows))
    print(os.path.join(out, "Money.icns"))


if __name__ == "__main__":
    main()
