#!/usr/bin/env python3
"""Draw tools/release/oxydesigner.png.

Original mark for the AppImage, the macOS bundle and the Windows installer:
a slate rounded square with the editor's terracotta accent and a white coat
hanger (the same glyph as `theme::brand_mark`). No third-party artwork. The
colours are the Oxy family tokens shared with OxyCharacter (ADR-0007).
"""

import math
import struct
import zlib
from pathlib import Path

W = H = 256
SS = 4  # supersamples per axis
SLATE = (25, 30, 39)
ACCENT = (224, 122, 79)
WHITE = (255, 255, 255)


def in_round_rect(x, y, inset, radius):
    left, top, right, bottom = inset, inset, W - inset, H - inset
    if x < left or x > right or y < top or y > bottom:
        return False
    cx = min(max(x, left + radius), right - radius)
    cy = min(max(y, top + radius), bottom - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius**2


def seg_dist(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - (ax + t * dx), py - (ay + t * dy))


C = W / 2
STROKE = 9.0
# Hanger: hook arc, neck, and a triangle (shoulders and bar), in pixels.
HOOK = (C, 82.0, 16.0)  # centre x, y, radius
NECK = ((C, 98.0), (C, 116.0))
TRI = [(C, 116.0), (C + 74.0, 168.0), (C - 74.0, 168.0)]


def on_hanger(x, y):
    hx, hy, r = HOOK
    d = math.hypot(x - hx, y - hy)
    ang = math.atan2(y - hy, x - hx)
    # Open at the lower left, like a real hook.
    if abs(d - r) <= STROKE / 2 and not (math.pi * 0.5 < ang < math.pi * 0.95):
        return True
    if seg_dist(x, y, *NECK[0], *NECK[1]) <= STROKE / 2:
        return True
    for i in range(3):
        a, b = TRI[i], TRI[(i + 1) % 3]
        if seg_dist(x, y, *a, *b) <= STROKE / 2:
            return True
    return False


def sample(x, y):
    if not in_round_rect(x, y, 12, 52):
        return None
    if on_hanger(x, y):
        return WHITE
    if in_round_rect(x, y, 40, 30):
        return ACCENT
    return SLATE


def pixel(px, py):
    acc = [0.0, 0.0, 0.0, 0.0]
    for sy in range(SS):
        for sx in range(SS):
            c = sample(px + (sx + 0.5) / SS, py + (sy + 0.5) / SS)
            if c is not None:
                acc[0] += c[0]
                acc[1] += c[1]
                acc[2] += c[2]
                acc[3] += 255
    n = SS * SS
    a = acc[3] / n
    if a == 0:
        return (0, 0, 0, 0)
    cover = acc[3] / 255
    return (round(acc[0] / cover), round(acc[1] / cover), round(acc[2] / cover), round(a))


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def main():
    rows = bytearray()
    for y in range(H):
        rows.append(0)
        for x in range(W):
            rows.extend(pixel(x, y))
    ihdr = struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)
    blob = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )
    out = Path(__file__).with_name("oxydesigner.png")
    out.write_bytes(blob)
    print(f"wrote {out} ({len(blob)} bytes)")


if __name__ == "__main__":
    main()
