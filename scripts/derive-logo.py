#!/usr/bin/env python3
# [INPUT]: brand/brand.json 的 appIcon（1024×1024 RGBA PNG，四周留有 macOS 图标透明边距）。纯 Python（zlib + struct），不依赖 PIL。
# [OUTPUT]: brand.json 的 logo 路径（默认 brand/logo.png）：裁到图标不透明主体、四周留 2% 边距、等比面积重采样到 512×512。
# [POS]: 换应用图标后生成应用内标志（侧栏、关于页、海报）。图标与标志同源，保持比例，不改动画面。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
"""Derive the in-app logo from the app icon: crop to the opaque tile, pad 2%, area-resample to 512 px."""
import json
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_SIZE = 512
MARGIN = 0.02
ALPHA_FLOOR = 8  # pixels at or below this alpha count as transparent when finding the tile


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        sys.exit(f"not a PNG: {path}")
    pos, idat, w = 8, b"", None
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        tag = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype not in (2, 6) or interlace:
                sys.exit("only 8-bit RGB/RGBA non-interlaced PNGs are supported")
        elif tag == b"IDAT":
            idat += body
        elif tag == b"IEND":
            break
    bpp = 4 if ctype == 6 else 3
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + ((a + b) >> 1)) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line if bpp == 4 else bytearray(
            v for px in range(w) for v in (*line[px * 3:px * 3 + 3], 255)))
        prev = line
    return w, h, rows


def write_png(path, size, pixels):
    raw = b"".join(b"\x00" + bytes(row) for row in pixels)
    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body) & 0xFFFFFFFF)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def opaque_bbox(w, h, rows):
    xs0, ys0, xs1, ys1 = w, h, -1, -1
    for y, row in enumerate(rows):
        for x in range(w):
            if row[x * 4 + 3] > ALPHA_FLOOR:
                xs0, xs1 = min(xs0, x), max(xs1, x)
                ys0, ys1 = min(ys0, y), max(ys1, y)
    if xs1 < 0:
        sys.exit("icon is fully transparent")
    return xs0, ys0, xs1 + 1, ys1 + 1


def weights(src0, src_len, dst_len):
    """For each output index: list of (source index, coverage) for a box filter over [src0, src0 + src_len)."""
    scale = src_len / dst_len
    out = []
    for d in range(dst_len):
        lo, hi = src0 + d * scale, src0 + (d + 1) * scale
        taps, s = [], int(lo)
        while s < hi:
            cover = min(hi, s + 1) - max(lo, s)
            if cover > 0:
                taps.append((s, cover / scale))
            s += 1
        out.append(taps)
    return out


def main():
    brand = json.load(open(os.path.join(ROOT, "brand", "brand.json"), encoding="utf-8"))
    src = os.path.join(ROOT, sys.argv[1] if len(sys.argv) > 1 else brand["appIcon"])
    dst = os.path.join(ROOT, brand["logo"])
    w, h, rows = read_png(src)
    x0, y0, x1, y1 = opaque_bbox(w, h, rows)
    side = max(x1 - x0, y1 - y0)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    # Square window around the tile with a small margin, so proportions stay exactly as drawn.
    win = side / (1 - 2 * MARGIN)
    wx0, wy0 = cx - win / 2, cy - win / 2
    # Premultiplied alpha so transparent pixels do not darken the tile's anti-aliased edge.
    def px(x, y):
        if x < 0 or y < 0 or x >= w or y >= h:
            return (0.0, 0.0, 0.0, 0.0)
        r, g, b, a = rows[y][x * 4:x * 4 + 4]
        f = a / 255
        return (r * f, g * f, b * f, float(a))
    hw = weights(wx0, win, OUT_SIZE)
    vw = weights(wy0, win, OUT_SIZE)
    needed_rows = sorted({s for taps in vw for s, _ in taps})
    horiz = {}
    for y in needed_rows:
        line = []
        for taps in hw:
            acc = [0.0, 0.0, 0.0, 0.0]
            for s, k in taps:
                p = px(s, y)
                for c in range(4):
                    acc[c] += p[c] * k
            line.append(acc)
        horiz[y] = line
    out_rows = []
    for taps in vw:
        row = bytearray()
        for xo in range(OUT_SIZE):
            acc = [0.0, 0.0, 0.0, 0.0]
            for s, k in taps:
                p = horiz[s][xo]
                for c in range(4):
                    acc[c] += p[c] * k
            a = acc[3]
            if a <= 0.5:
                row += b"\x00\x00\x00\x00"
                continue
            f = 255 / a
            row += bytes(min(255, round(acc[c] * f)) for c in range(3)) + bytes([min(255, round(a))])
        out_rows.append(row)
    write_png(dst, OUT_SIZE, out_rows)
    print(f"logo {os.path.relpath(dst, ROOT)} ← {os.path.relpath(src, ROOT)} tile {x1 - x0}×{y1 - y0} at ({x0},{y0})")


if __name__ == "__main__":
    main()
