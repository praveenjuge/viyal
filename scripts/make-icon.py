#!/usr/bin/env python3
"""Builds assets/icon.png and assets/AppIcon.icns from assets/icon-source.png.

The source is a 1024px square render of the tile. This fits it to Apple's icon grid
(an 824px tile in a 1024px canvas), cuts the macOS continuous-corner shape, adds the
standard soft shadow, and zooms the artwork for the 16 and 32 point sizes so the
sparkle still reads there. Needs Pillow.
"""
import math, os, subprocess, tempfile
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.join(os.path.dirname(__file__), "..")
SRC = os.path.join(ROOT, "assets/icon-source.png")
N, T, O = 1024, 824, 100


def squircle(size, n=5.0, ss=4):
    m, half = size * ss, size * ss / 2
    pts = []
    for i in range(2000):
        t = 2 * math.pi * i / 2000
        c, s = math.cos(t), math.sin(t)
        pts.append((half + half * math.copysign(abs(c) ** (2 / n), c), half + half * math.copysign(abs(s) ** (2 / n), s)))
    mask = Image.new("L", (m, m), 0)
    ImageDraw.Draw(mask).polygon(pts, fill=255)
    return mask.resize((size, size), Image.LANCZOS)


def icon(zoom=1.0):
    src = Image.open(SRC).convert("RGBA")
    inset = 8 + (1 - 1 / zoom) * 504
    tile = src.crop((inset, inset, 1024 - inset, 1024 - inset)).resize((T, T), Image.LANCZOS)
    mask = squircle(T)
    tile.putalpha(mask)
    shadow_alpha = Image.new("L", (N, N), 0)
    shadow_alpha.paste(mask, (O, O + 14))
    shadow_alpha = shadow_alpha.filter(ImageFilter.GaussianBlur(20)).point(lambda a: int(a * 0.32))
    out = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    shadow = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    shadow.putalpha(shadow_alpha)
    out.alpha_composite(shadow)
    out.alpha_composite(tile, (O, O))
    return out


full, small = icon(), icon(zoom=1.35)
full.save(os.path.join(ROOT, "assets/icon.png"))
with tempfile.TemporaryDirectory() as tmp:
    iconset = os.path.join(tmp, "AppIcon.iconset")
    os.mkdir(iconset)
    for pt in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            px = pt * scale
            art = small if pt <= 32 else full
            art.resize((px, px), Image.LANCZOS).save(os.path.join(iconset, f"icon_{pt}x{pt}{suffix}.png"))
    subprocess.run(["iconutil", "-c", "icns", iconset, "-o", os.path.join(ROOT, "assets/AppIcon.icns")], check=True)
print("Wrote assets/icon.png and assets/AppIcon.icns")
