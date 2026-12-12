#!/usr/bin/env python3
"""sheet.py out.png a.png b.png c.png d.png: a 2x2 contact sheet of four PNGs (8-bit RGB/RGBA), no libraries."""
import struct, sys, zlib

def read(path):
    data = open(path, 'rb').read()
    pos, chunks, idat = 8, {}, b''
    while pos < len(data):
        n, kind = struct.unpack('>I4s', data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b'IHDR': w, h, depth, color = struct.unpack('>IIBB', body[:10])
        if kind == b'IDAT': idat += body
        pos += 12 + n
    bpp = {2: 3, 6: 4}[color]
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev = [], bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        if f == 1:
            for i in range(bpp, stride): line[i] = (line[i] + line[i - bpp]) & 255
        elif f == 2:
            for i in range(stride): line[i] = (line[i] + prev[i]) & 255
        elif f == 3:
            for i in range(stride): line[i] = (line[i] + (((line[i - bpp] if i >= bpp else 0) + prev[i]) >> 1)) & 255
        elif f == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0; b = prev[i]; c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c; pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        if bpp == 4:
            rgb = bytearray(w * 3); rgb[0::3] = line[0::4]; rgb[1::3] = line[1::4]; rgb[2::3] = line[2::4]
        else: rgb = line
        rows.append(bytes(rgb)); prev = line
    return w, h, rows

def main():
    out, paths = sys.argv[1], sys.argv[2:6]
    imgs = [read(p) for p in paths]
    cw = max(i[0] for i in imgs); gap = 8
    top_h = max(imgs[0][1], imgs[1][1]); bot_h = max(imgs[2][1], imgs[3][1])
    W, H = cw * 2 + gap, top_h + bot_h + gap
    pad = lambda row, w: row + b'\x80' * ((cw - w) * 3)
    canvas = []
    for (l, r), hh in (((imgs[0], imgs[1]), top_h), ((imgs[2], imgs[3]), bot_h)):
        for y in range(hh):
            a = pad(l[2][y], l[0]) if y < l[1] else b'\x80' * (cw * 3)
            b = pad(r[2][y], r[0]) if y < r[1] else b'\x80' * (cw * 3)
            canvas.append(b'\x00' + a + b'\x80' * (gap * 3) + b)
        if hh is top_h and len(canvas) == top_h:
            canvas.extend([b'\x00' + b'\x80' * (W * 3)] * gap)
    def chunk(kind, body): return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff)
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', W, H, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(b''.join(canvas), 6)) + chunk(b'IEND', b'')
    open(out, 'wb').write(png)

main()
