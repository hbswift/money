#!/usr/bin/env python3
"""Money's app icon: the artwork in Money.png, at every size macOS asks for, in an .icns.

    python3 -I packaging/icon/make_icon.py OUT_DIR

writes OUT_DIR/Money.icns and OUT_DIR/icon_<size>.png for each size. Standard library only (the
build container has no imaging library), deterministic: the same artwork always gives the same
bytes.

Money.png beside this script is the owner's artwork (December 2026): a mint "M" on a dark
rounded square, 1254 pixels square, on a transparent ground. The script changes nothing in it
but where it sits and how big it is:

- the rounded square is found by its opacity and put on Apple's macOS icon grid: 824 points of
  a 1024 canvas, centred (the artwork has it a little smaller and a little low);
- the near-invisible speckle outside the square (opacity of 8 in 255 or less) is made fully
  transparent;
- 1024 pixels is resampled from the artwork by area (each pixel the average of what it
  covers, colours weighted by opacity so the edge has no fringe), and each smaller size is
  the average of the one twice its size.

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
BODY = 824  # the rounded square's side on the 1024 grid
SPECKLE = 8  # opacity at or below this is treated as none
SOLID = 128  # opacity above this is the shape, when measuring it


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


def placed(width, height, rows):
    """The artwork on the 1024 grid: four planes (red, green, blue each times opacity, and
    opacity), each a list of rows of floats."""
    x0, y0, x1, y1 = bounds(width, height, rows)
    side = max(x1 - x0, y1 - y0) * CANVAS / BODY  # how much of the artwork the canvas shows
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

    cache, planes = {}, [[], [], [], []]
    for row in down:
        used = [(j, s) for j, s in row if s > 0]
        for j, _ in used:
            if j not in cache:
                cache[j] = squeezed(j)
        for j in [j for j in cache if j < min((j for j, _ in used), default=0)]:
            del cache[j]
        for k in range(4):
            planes[k].append(blend([cache[j][k] for j, _ in used], [s for _, s in used]) if used else [0.0] * CANVAS)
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


# The .icns entries, each a PNG: (type, pixel size). 'icp4'..'icp6' and 'ic07'..'ic14' all take
# PNG data on macOS 10.7 and later; the @2x types share pixel sizes with the 1x ones.
ICNS_TYPES = [
    (b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512),
    (b"ic10", 1024), (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
]


def icns(pngs):
    body = b"".join(kind + struct.pack(">I", 8 + len(pngs[size])) + pngs[size] for kind, size in ICNS_TYPES)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: make_icon.py OUT_DIR")
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    planes, size, pngs = placed(*decode(SOURCE)), CANVAS, {}
    smallest = min(s for _, s in ICNS_TYPES)
    while size >= smallest:
        pngs[size] = png(size, pixels(planes))
        with open(os.path.join(out, f"icon_{size}.png"), "wb") as f:
            f.write(pngs[size])
        if size > smallest:
            planes = halved(planes)
        size //= 2
    with open(os.path.join(out, "Money.icns"), "wb") as f:
        f.write(icns(pngs))
    print(os.path.join(out, "Money.icns"))


if __name__ == "__main__":
    main()
