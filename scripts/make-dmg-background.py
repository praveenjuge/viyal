#!/usr/bin/env python3
"""Draws the DMG window background: packaging/dmg/background.png and background@2x.png.

A light, cool base with a faint sheet of outline icons (Viyal is an icon manager), clear space
around the two Finder icons, and one navy arrow from the app to Applications. The positions here
must match packaging/dmg/settings.py.

    python3 scripts/make-dmg-background.py   # needs Pillow
"""

import math
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 660, 400
APP = (170, 172)
APPS = (490, 172)
NAVY = (30, 42, 92)
OUT = Path(__file__).resolve().parent.parent / "packaging" / "dmg"


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def draw(s):
    w, h = W * s, H * s

    # Base: a soft vertical gradient.
    top, bottom = (247, 248, 252), (233, 237, 246)
    base = Image.new("RGB", (1, h))
    for y in range(h):
        base.putpixel((0, y), lerp(top, bottom, y / (h - 1)))
    img = base.resize((w, h)).convert("RGBA")

    # A faint blue glow behind each icon.
    glow = Image.new("L", (w, h), 0)
    gd = ImageDraw.Draw(glow)
    for (cx, cy), r, a in ((APP, 120, 42), (APPS, 105, 26)):
        gd.ellipse([(cx - r) * s, (cy - r) * s, (cx + r) * s, (cy + r) * s], fill=a)
    glow = glow.filter(ImageFilter.GaussianBlur(48 * s))
    tint = Image.new("RGBA", (w, h), (92, 120, 220, 255))
    tint.putalpha(glow)
    img = Image.alpha_composite(img, tint)

    # The sheet of outline icons, cycling through a few simple shapes.
    sheet = Image.new("L", (w, h), 0)
    sd = ImageDraw.Draw(sheet)
    step, half, lw = 40 * s, 7 * s, max(1, round(1.4 * s))
    shapes = ["circle", "square", "sparkle", "triangle", "plus", "heart"]
    for row, y in enumerate(range(step // 2, h, step)):
        for col, x in enumerate(range(step // 2 + (row % 2) * step // 2, w, step)):
            kind = shapes[(row * 3 + col) % len(shapes)]
            box = [x - half, y - half, x + half, y + half]
            if kind == "circle":
                sd.ellipse(box, outline=255, width=lw)
            elif kind == "square":
                sd.rounded_rectangle(box, radius=3 * s, outline=255, width=lw)
            elif kind == "triangle":
                sd.polygon([(x, y - half), (x + half, y + half * 0.8), (x - half, y + half * 0.8)], outline=255, width=lw)
            elif kind == "plus":
                sd.line([x - half, y, x + half, y], fill=255, width=lw)
                sd.line([x, y - half, x, y + half], fill=255, width=lw)
            elif kind == "sparkle":
                k = half * 0.28
                pts = [(x, y - half), (x + k, y - k), (x + half, y), (x + k, y + k),
                       (x, y + half), (x - k, y + k), (x - half, y), (x - k, y - k)]
                sd.polygon(pts, outline=255, width=lw)
            else:  # heart
                r = half * 0.5
                sd.arc([x - half, y - half * 0.7, x, y + half * 0.3 - 1], 150, 360, fill=255, width=lw)
                sd.arc([x, y - half * 0.7, x + half, y + half * 0.3 - 1], 180, 30, fill=255, width=lw)
                sd.line([x - half * 0.93, y - r * 0.1, x, y + half * 0.85], fill=255, width=lw)
                sd.line([x + half * 0.93, y - r * 0.1, x, y + half * 0.85], fill=255, width=lw)

    # Clear the sheet around the icons and the arrow, fading in towards the edges.
    clear = Image.new("L", (w, h), 255)
    cd = ImageDraw.Draw(clear)
    cd.rounded_rectangle([(APP[0] - 110) * s, (APP[1] - 100) * s, (APPS[0] + 110) * s, (APPS[1] + 115) * s], radius=90 * s, fill=0)
    clear = clear.filter(ImageFilter.GaussianBlur(36 * s))
    sheet = ImageChops.multiply(sheet, clear).point(lambda v: v * 0.10)
    ink = Image.new("RGBA", (w, h), NAVY + (255,))
    ink.putalpha(sheet)
    img = Image.alpha_composite(img, ink)

    # The arrow: a gentle arc over the gap, drawn at 4x and scaled down for smooth edges.
    a = 4
    layer = Image.new("RGBA", (W * s * a, H * s * a), (0, 0, 0, 0))
    ad = ImageDraw.Draw(layer)
    u = s * a
    cy = APP[1]
    p0, p1, p2, p3 = (262, cy - 8), (305, cy - 42), (355, cy - 42), (398, cy - 8)
    pts = []
    for i in range(65):
        t = i / 64
        x = (1 - t) ** 3 * p0[0] + 3 * (1 - t) ** 2 * t * p1[0] + 3 * (1 - t) * t ** 2 * p2[0] + t ** 3 * p3[0]
        y = (1 - t) ** 3 * p0[1] + 3 * (1 - t) ** 2 * t * p1[1] + 3 * (1 - t) * t ** 2 * p2[1] + t ** 3 * p3[1]
        pts.append((x * u, y * u))
    color = NAVY + (215,)
    stroke = round(2.6 * u)
    ad.line(pts, fill=color, width=stroke, joint="curve")
    for x, y in (pts[0], pts[-1]):
        r = stroke / 2
        ad.ellipse([x - r, y - r, x + r, y + r], fill=color)
    # Arrowhead along the curve's final direction.
    ex, ey = pts[-1]
    dx, dy = ex - pts[-4][0], ey - pts[-4][1]
    ang = math.atan2(dy, dx)
    head = 11 * u
    for side in (-1, 1):
        hx = ex - head * math.cos(ang + side * 0.5)
        hy = ey - head * math.sin(ang + side * 0.5)
        ad.line([(hx, hy), (ex, ey)], fill=color, width=stroke)
        r = stroke / 2
        ad.ellipse([hx - r, hy - r, hx + r, hy + r], fill=color)
    layer = layer.resize((w, h), Image.LANCZOS)
    img = Image.alpha_composite(img, layer)

    return img.convert("RGB")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    draw(1).save(OUT / "background.png")
    draw(2).save(OUT / "background@2x.png")
    print("wrote", OUT / "background.png", "and @2x")
