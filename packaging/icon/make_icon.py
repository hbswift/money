#!/usr/bin/env python3
"""Money's app icon: drawn from the geometry below, at every size macOS asks for, into an .icns.

    python3 -I packaging/icon/make_icon.py OUT_DIR

writes OUT_DIR/Money.icns, OUT_DIR/icon_<size>.png for each size, and OUT_DIR/Money.svg (the
same drawing, for looking at). Standard library only (the build container has no numpy or SVG
renderer), deterministic: the same script always writes the same bytes.

The drawing: Apple's macOS icon grid (a 1024 canvas, the body an 824-point rounded square at
100,100 with continuous corners and a soft shadow below), a calm blue gradient like the app's
accent, and a white line chart rising left to right over a faint area, ending in a warm dot:
a balance growing. Every shape is a signed distance, so each size is rendered directly from
the geometry with exact antialiasing rather than scaled down from 1024. Below 64 pixels the
line and dot are drawn bolder so they stay legible.
"""

import math
import os
import struct
import sys
import zlib

CANVAS = 1024.0
BODY = (100.0, 100.0, 924.0, 924.0)  # the rounded square, on the 1024 grid
SQUIRCLE_N = 5.0  # superellipse exponent: close to Apple's continuous-corner shape
TOP = (0x4C, 0x94, 0xE6)  # gradient, top to bottom
BOTTOM = (0x1D, 0x4F, 0xA6)
SHADOW = (0.0, 12.0, 26.0, 0.30)  # dx, dy, softness, opacity
DOT = (1.0, 0.80, 0.30)  # the warm end of the line


def chart(size):
    """The glyph on the 1024 grid: the line's points, its width, the end dot's radius, and the
    baseline of the area under it. Bolder below 64 pixels."""
    points = [(248.0, 650.0), (398.0, 520.0), (528.0, 590.0), (770.0, 340.0)]
    if size < 64:
        return points, 92.0, 70.0, 780.0
    return points, 64.0, 54.0, 780.0


def segment_distance(x, y, a, b):
    (ax, ay), (bx, by) = a, b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(x - ax - t * dx, y - ay - t * dy)


def line_y(points, x):
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        if ax <= x <= bx:
            return ay + (by - ay) * (x - ax) / (bx - ax)
    return None


def squircle_distance(x, y):
    """Approximate signed distance (in grid points) to the superellipse body."""
    x0, y0, x1, y1 = BODY
    cx, cy, a = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2
    u, v = abs(x - cx) / a, abs(y - cy) / a
    n = SQUIRCLE_N
    f = u ** n + v ** n
    if f == 0:
        return -a
    # f^(1/n) - 1 is a distance-like field in units of a; scale by its gradient length.
    g = f ** (1.0 / n)
    du = u ** (n - 1) * f ** (1.0 / n - 1) if u > 0 else 0.0
    dv = v ** (n - 1) * f ** (1.0 / n - 1) if v > 0 else 0.0
    grad = math.hypot(du, dv) or 1.0
    return (g - 1.0) * a / grad


def rounded_rect_distance(x, y, x0, y0, x1, y1, r):
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    hx, hy = (x1 - x0) / 2 - r, (y1 - y0) / 2 - r
    qx, qy = abs(x - cx) - hx, abs(y - cy) - hy
    outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
    return outside + min(max(qx, qy), 0.0) - r


def coverage(d, px):
    """Pixel coverage of a shape at signed distance `d` (grid points), one pixel being `px`."""
    return min(1.0, max(0.0, 0.5 - d / px))


def over(dst, src_rgb, src_a):
    r, g, b, a = dst
    out_a = src_a + a * (1 - src_a)
    if out_a <= 0:
        return (0.0, 0.0, 0.0, 0.0)
    mix = lambda s, d: (s * src_a + d * a * (1 - src_a)) / out_a
    return (mix(src_rgb[0], r), mix(src_rgb[1], g), mix(src_rgb[2], b), out_a)


def render(size):
    px = CANVAS / size  # grid points per pixel
    points, width, dot, base = chart(size)
    sdx, sdy, soft, sop = SHADOW
    rows = []
    for j in range(size):
        y = (j + 0.5) * px
        t = min(1.0, max(0.0, (y - BODY[1]) / (BODY[3] - BODY[1])))
        bg = tuple((TOP[k] + (BOTTOM[k] - TOP[k]) * t) / 255.0 for k in range(3))
        row = bytearray()
        for i in range(size):
            x = (i + 0.5) * px
            c = (0.0, 0.0, 0.0, 0.0)
            # Soft shadow under the body.
            ds = squircle_distance(x - sdx, y - sdy)
            if ds < soft:
                s = 1.0 - min(1.0, max(0.0, (ds + soft * 0.25) / (soft * 1.25)))
                c = over(c, (0.0, 0.0, 0.0), sop * s * s)
            d = squircle_distance(x, y)
            body = coverage(d, px)
            if body > 0:
                # A faint lighter rim at the top edge gives the body some depth.
                rim = 0.10 * max(0.0, 1.0 - (y - BODY[1]) / 60.0) if d > -8 else 0.0
                c = over(c, tuple(min(1.0, v + rim) for v in bg), body)
                # The area under the line, faint; then the line; then the dot at its end.
                ly = line_y(points, x)
                if ly is not None:
                    d_area = max(ly - y, y - base, points[0][0] - x, x - points[-1][0])
                    fade = 1.0 - 0.85 * min(1.0, max(0.0, (y - ly) / (base - ly)))
                    a = coverage(d_area, px) * 0.30 * fade * body
                    if a > 0:
                        c = over(c, (1.0, 1.0, 1.0), a)
                d_line = min(segment_distance(x, y, p, q) for p, q in zip(points, points[1:])) - width / 2
                a = coverage(d_line, px) * body
                if a > 0:
                    c = over(c, (1.0, 1.0, 1.0), a)
                ex, ey = points[-1]
                a = coverage(math.hypot(x - ex, y - ey) - dot, px) * body
                if a > 0:
                    c = over(c, DOT, a)
            row += bytes(int(round(v * 255)) for v in c)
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


def svg():
    x0, y0, x1, y1 = BODY
    top = "#%02x%02x%02x" % TOP
    bottom = "#%02x%02x%02x" % BOTTOM
    points, width, dot, base = chart(1024)
    line = " ".join(f"{x:g},{y:g}" for x, y in points)
    area = f"{points[0][0]:g},{base:g} {line} {points[-1][0]:g},{base:g}"
    ex, ey = points[-1]
    glyph = (
        f'  <polygon points="{area}" fill="#fff" fill-opacity="0.18"/>\n'
        f'  <polyline points="{line}" fill="none" stroke="#fff" stroke-width="{width:g}" stroke-linecap="round" stroke-linejoin="round"/>\n'
        f'  <circle cx="{ex:g}" cy="{ey:g}" r="{dot:g}" fill="#%02x%02x%02x"/>' % tuple(int(v * 255) for v in DOT)
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by packaging/icon/make_icon.py; edit that, not this. (Corners approximated by rx.) -->
  <defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/>
  </linearGradient></defs>
  <rect x="{x0:g}" y="{y0:g}" width="{x1 - x0:g}" height="{y1 - y0:g}" rx="185" fill="url(#bg)"/>
{glyph}
</svg>
"""


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: make_icon.py OUT_DIR")
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    pngs = {}
    for size in sorted({s for _, s in ICNS_TYPES}):
        pngs[size] = png(size, render(size))
        with open(os.path.join(out, f"icon_{size}.png"), "wb") as f:
            f.write(pngs[size])
    with open(os.path.join(out, "Money.icns"), "wb") as f:
        f.write(icns(pngs))
    with open(os.path.join(out, "Money.svg"), "w") as f:
        f.write(svg())
    print(os.path.join(out, "Money.icns"))


if __name__ == "__main__":
    main()
