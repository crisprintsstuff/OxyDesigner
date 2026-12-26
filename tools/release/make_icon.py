#!/usr/bin/env python3
"""Draw tools/release/oxydesigner.png.

The OxyDesigner mark for the editor window, the AppImage, the macOS bundle and
the Windows installer: a teal double ring split along a diagonal, on a dark
rounded square. It redraws the mark of `docs/images/banner.jpg`. Keep the
proportions and colour stops in step with `theme::brand_mark`.
"""

import math
import struct
import zlib
from pathlib import Path

W = H = 256
SS = 4  # supersamples per axis
TILE = (17, 23, 31)

# Proportions of the outer radius: ring boundaries and half the split's width.
R = 88.0
MIDDLE = 0.752
INNER = 0.527
GAP = 0.079
RIM = 0.02
# Colours every 15 degrees, counter-clockwise from +x. The entries at 45 and
# 225 degrees lie in the split and repeat a neighbour.
OUTER_STOPS = [
    (44, 152, 154), (66, 195, 192), (76, 216, 206), (76, 216, 206),
    (50, 156, 169), (75, 183, 188), (112, 210, 212), (168, 238, 234),
    (200, 254, 248), (158, 233, 232), (132, 222, 223), (104, 206, 208),
    (73, 176, 181), (41, 143, 156), (35, 130, 139), (35, 130, 139),
    (50, 136, 146), (38, 112, 126), (34, 122, 130), (41, 161, 162),
    (54, 210, 195), (43, 178, 173), (29, 117, 127), (36, 124, 133),
]
INNER_STOPS = [
    (56, 146, 155), (42, 131, 140), (44, 130, 140), (44, 130, 140),
    (42, 182, 173), (32, 147, 152), (32, 120, 132), (24, 105, 121),
    (24, 102, 112), (24, 106, 119), (28, 111, 122), (28, 118, 131),
    (42, 149, 157), (58, 184, 180), (77, 221, 209), (77, 221, 209),
    (38, 118, 128), (50, 134, 144), (70, 164, 172), (98, 198, 196),
    (122, 217, 217), (144, 227, 224), (106, 205, 205), (84, 179, 181),
]


def in_round_rect(x, y, inset, radius):
    left, top, right, bottom = inset, inset, W - inset, H - inset
    if x < left or x > right or y < top or y > bottom:
        return False
    cx = min(max(x, left + radius), right - radius)
    cy = min(max(y, top + radius), bottom - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius**2


def ring_color(stops, x, y):
    """Colour at the direction (x, y), with y pointing up."""
    t = math.degrees(math.atan2(y, x)) / 15.0
    # The split jumps from one stop to the next instead of blending.
    i = math.floor(t)
    f = t - i
    if i % 12 == 3:
        f = 1.0 if (x - y) * (1.0 if i % 24 == 3 else -1.0) < 0 else 0.0
    a, b = stops[i % 24], stops[(i + 1) % 24]
    return tuple(p + (q - p) * f for p, q in zip(a, b))


def mark(x, y):
    """Colour of the mark at (x, y) in outer radii from its centre, or None."""
    r = math.hypot(x, y)
    if not INNER <= r <= 1.0 or abs(x - y) / math.sqrt(2.0) < GAP:
        return None
    color = ring_color(OUTER_STOPS if r > MIDDLE else INNER_STOPS, x, y)
    # Light catches the outer rim and the step between the rings.
    lift = 0.25 if r > 1.0 - RIM else 0.55 if abs(r - MIDDLE) < RIM / 2 else 0.0
    return tuple(c + (255 - c) * lift for c in color)


def sample(x, y):
    if not in_round_rect(x, y, 12, 52):
        return None
    return mark((x - W / 2) / R, (H / 2 - y) / R) or TILE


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
