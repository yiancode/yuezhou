#!/usr/bin/env python3
# [INPUT]: 无。纯 Python（zlib + struct），不依赖 PIL。
# [OUTPUT]: assets/platforms/zsxq.png 与 assets/platforms/wordpress.png（64×64 RGBA）。
# [POS]: 本分支新增平台（知识星球、WordPress）的中性占位图标：几何字形，不使用任何第三方商标图案。可直接替换这两张 PNG。
# [PROTOCOL]: Update this header on change, then check AGENTS.md
"""Draw neutral 64x64 glyph badges for platforms added on this branch."""
import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZE = 64
SS = 4  # supersampling per axis


def write_png(path, pixels):
    raw = b"".join(b"\x00" + bytes(c for px in row for c in px) for row in pixels)
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def rounded(x, y, r):
    cx = min(max(x, r), SIZE - r)
    cy = min(max(y, r), SIZE - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def in_polygon(x, y, pts):
    inside = False
    j = len(pts) - 1
    for i in range(len(pts)):
        xi, yi = pts[i]
        xj, yj = pts[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            inside = not inside
        j = i
    return inside


def seg_dist(px, py, a, b):
    (ax, ay), (bx, by) = a, b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - (ax + t * dx), py - (ay + t * dy))


def render(bg, fg, in_shape, in_glyph):
    rows = []
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            shape = glyph = 0
            for sy in range(SS):
                for sx in range(SS):
                    fx, fy = x + (sx + 0.5) / SS, y + (sy + 0.5) / SS
                    if in_shape(fx, fy):
                        shape += 1
                        if in_glyph(fx, fy):
                            glyph += 1
            n = SS * SS
            if shape == 0:
                row.append((0, 0, 0, 0))
                continue
            g = glyph / shape
            rgb = tuple(round(bg[i] * (1 - g) + fg[i] * g) for i in range(3))
            row.append(rgb + (round(255 * shape / n),))
        rows.append(row)
    return rows


def star(cx, cy, r_out, r_in):
    pts = []
    for k in range(10):
        r = r_out if k % 2 == 0 else r_in
        a = -math.pi / 2 + k * math.pi / 5
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def main():
    out = os.path.join(ROOT, "assets", "platforms")
    star_pts = star(32, 33.5, 21, 8.6)
    write_png(
        os.path.join(out, "zsxq.png"),
        render((0x1E, 0x9E, 0x7A), (0xFF, 0xFF, 0xFF), lambda x, y: rounded(x, y, 14), lambda x, y: in_polygon(x, y, star_pts)),
    )
    w = [(14, 19), (23, 46), (32, 25), (41, 46), (50, 19)]
    write_png(
        os.path.join(out, "wordpress.png"),
        render(
            (0x2E, 0x4A, 0x66),
            (0xFF, 0xFF, 0xFF),
            lambda x, y: (x - 32) ** 2 + (y - 32) ** 2 <= 31.5 ** 2,
            lambda x, y: min(seg_dist(x, y, w[i], w[i + 1]) for i in range(4)) <= 3.4,
        ),
    )


if __name__ == "__main__":
    main()
