#!/usr/bin/env python3
# [INPUT]: 无。纯 Python（zlib + struct），不依赖 PIL。
# [OUTPUT]: brand/app-icon.png（1024，macOS 图标留白）与 brand/logo.png（512，应用内标志）。
# [POS]: 品牌名与图标定稿前使用的中性占位图标生成器。现已由「阅舟」图标取代（brand/app-icon.png，logo 用 derive-logo.py 生成）；勿再运行，否则会覆盖正式图标。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
"""Draw a neutral placeholder icon: a rounded square with a plain open book."""
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOP = (0x24, 0x3B, 0x55)     # slate blue
BOTTOM = (0x14, 0x24, 0x38)
PAGE = (0xF4, 0xF1, 0xEA)
SPINE = (0xB8, 0xC4, 0xD2)


def rounded_rect(x, y, x0, y0, x1, y1, r):
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def in_quad(x, y, pts):
    # Convex quad, points clockwise.
    sign = None
    for i in range(4):
        ax, ay = pts[i]
        bx, by = pts[(i + 1) % 4]
        c = (bx - ax) * (y - ay) - (by - ay) * (x - ax)
        s = c >= 0
        if sign is None:
            sign = s
        elif s != sign:
            return False
    return True


def shade(u, v, margin):
    """Colour of the unit-square point (u, v) or None outside the icon."""
    inner = 1.0 - 2 * margin
    if not rounded_rect(u, v, margin, margin, 1 - margin, 1 - margin, 0.225 * inner):
        return None
    t = (v - margin) / inner
    bg = tuple(int(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3))
    # Open book centred in the tile, in tile-relative coordinates.
    s = lambda px, py: (margin + px * inner, margin + py * inner)
    left = [s(0.20, 0.30), s(0.49, 0.36), s(0.49, 0.74), s(0.20, 0.68)]
    right = [s(0.51, 0.36), s(0.80, 0.30), s(0.80, 0.68), s(0.51, 0.74)]
    if in_quad(u, v, left) or in_quad(u, v, right):
        return PAGE
    spine = [s(0.49, 0.36), s(0.51, 0.36), s(0.51, 0.74), s(0.49, 0.74)]
    if in_quad(u, v, spine):
        return SPINE
    return bg


def render(size, margin, ss=2):
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            acc = [0, 0, 0, 0]
            for sy in range(ss):
                for sx in range(ss):
                    c = shade((x + (sx + 0.5) / ss) / size, (y + (sy + 0.5) / ss) / size, margin)
                    if c is not None:
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; acc[3] += 255
            n = ss * ss
            a = acc[3] // n
            if a:
                cov = acc[3] / 255
                row += bytes((int(acc[0] / cov), int(acc[1] / cov), int(acc[2] / cov), a))
            else:
                row += b"\0\0\0\0"
        rows.append(bytes(row))
    return b"".join(rows)


def write_png(path, size, raw):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def main():
    out = os.path.join(ROOT, "brand")
    os.makedirs(out, exist_ok=True)
    # macOS icon grid: 824 pt tile inside a 1024 canvas.
    write_png(os.path.join(out, "app-icon.png"), 1024, render(1024, 100 / 1024))
    write_png(os.path.join(out, "logo.png"), 512, render(512, 0.02))
    print("wrote brand/app-icon.png and brand/logo.png", file=sys.stderr)


if __name__ == "__main__":
    main()
