"""Rebuilds the site's screenshot sizes and video poster. Needs Pillow and ffmpeg.

Run from site/: python3 scripts/media.py
"""
import subprocess, tempfile
from PIL import Image

shot = Image.open("../assets/screenshot.png").convert("RGBA")
shot.save("public/screenshot.webp", quality=86, method=6)
for w in (1000, 1600):
    shot.resize((w, round(shot.height * w / shot.width)), Image.LANCZOS).save(f"public/screenshot-{w}.webp", quality=86, method=6)

with tempfile.NamedTemporaryFile(suffix=".png") as f:
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", "0.5", "-i", "public/demo.mp4", "-frames:v", "1", f.name], check=True)
    Image.open(f.name).convert("RGB").save("public/demo-poster.webp", quality=80, method=6)
