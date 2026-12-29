#!/usr/bin/env python3
"""Regenerate every icon the app needs from assets/branding/logo.png.

Writes, next to the logo:
  icon16.rgba / icon32.rgba / icon64.rgba — raw RGBA for the window icon
  icon.ico                              — multi-size Windows icon
  icon.icns                             — macOS bundle icon (needs iconutil)
  iconset pngs                          — intermediate, kept for inspection
  mark.png                              — the mark without its black square,
                                          for drawing inside the app

Run:  python3 packaging/make_icons.py   (needs Pillow)
"""

import os
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "branding")
SRC = os.path.join(ROOT, "logo.png")


def squircle_mask(size: int) -> Image.Image:
    """the macOS rounded-rect shape, as a mask — corners fully transparent"""
    mask = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(mask)
    radius = int(size * 0.2237)  # the proportion apple's icons use
    d.rounded_rectangle([0, 0, size - 1, size - 1], radius=radius, fill=255)
    return mask


def cut_out(logo: Image.Image) -> Image.Image:
    """The mark lifted off its black ground. How bright a pixel is says how
    much of the mark covers it."""
    r, g, b = logo.convert("RGB").split()
    light = ImageChops.lighter(ImageChops.lighter(r, g), b)
    cover = light.point(lambda v: 0 if v < 10 else min(255, round(v * 255 / 250)))
    # let the colours run out past the edges, so none of the black comes along
    runs = logo.convert("RGB")
    spread = runs.filter(ImageFilter.GaussianBlur(4))
    weight = cover.filter(ImageFilter.GaussianBlur(4))
    solid = cover.point(lambda v: 255 if v == 255 else 0)
    around = Image.merge("RGB", [
        Image.frombytes("L", band.size, bytes(min(255, c * 255 // w) if w else 0 for c, w in zip(band.tobytes(), weight.tobytes())))
        for band in spread.split()
    ])  # fmt: skip
    out = Image.composite(runs, around, solid).convert("RGBA")
    out.putalpha(cover)
    box = cover.getbbox()
    height = 256
    return out.crop(box).resize((round((box[2] - box[0]) * height / (box[3] - box[1])), height), Image.LANCZOS)


def main() -> None:
    logo = Image.open(SRC).convert("RGBA")
    cut_out(logo).save(os.path.join(ROOT, "mark.png"), optimize=True)

    # ---- raw rgba for the runtime window icon (full-bleed, as drawn) ----
    for side in (16, 32, 64):
        small = logo.resize((side, side), Image.LANCZOS)
        with open(os.path.join(ROOT, f"icon{side}.rgba"), "wb") as f:
            f.write(small.tobytes())

    # ---- windows .ico: full-bleed square, the windows way ----
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    logo.save(os.path.join(ROOT, "icon.ico"), format="ICO", sizes=ico_sizes)

    # ---- macOS .icns: the same mark inside the platform's rounded shape ----
    setdir = os.path.join(ROOT, "icon.iconset")
    os.makedirs(setdir, exist_ok=True)
    frames = {
        "icon_16x16.png": 16,
        "icon_16x16@2x.png": 32,
        "icon_32x32.png": 32,
        "icon_32x32@2x.png": 64,
        "icon_128x128.png": 128,
        "icon_128x128@2x.png": 256,
        "icon_256x256.png": 256,
        "icon_256x256@2x.png": 512,
        "icon_512x512.png": 512,
        "icon_512x512@2x.png": 1024,
    }
    for name, side in frames.items():
        frame = logo.resize((side, side), Image.LANCZOS)
        rounded = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        rounded.paste(frame, (0, 0), squircle_mask(side))
        rounded.save(os.path.join(setdir, name))
    try:
        subprocess.run(["iconutil", "-c", "icns", setdir, "-o", os.path.join(ROOT, "icon.icns")], check=True)
        print("icon.icns written")
    except (subprocess.CalledProcessError, FileNotFoundError):
        print("iconutil missing — icon.icns skipped (the .iconset is still there)", file=sys.stderr)

    print("icons written to", ROOT)


if __name__ == "__main__":
    main()
