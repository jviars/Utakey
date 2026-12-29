#!/usr/bin/env python3
"""Regenerate every icon the app needs from assets/branding/logo.png.

The logo is cream and lime on black. The app itself is light, so its icon is
too: the same mark in ink and lime on a white tile with round corners.

Writes, next to the logo:
  icon16.rgba / icon32.rgba / icon64.rgba: raw RGBA for the window icon
  icon.ico: Windows icon in several sizes
  linux/*.png: the same for a Linux desktop
  icon.icns: macOS bundle icon (needs iconutil)
  iconset pngs: on the way to it, kept for inspection
  mark.png: the mark with nothing behind it, for drawing inside the app

Run:  python3 packaging/make_icons.py   (needs Pillow)
"""

import os
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "branding")
SRC = os.path.join(ROOT, "logo.png")


INK = (15, 15, 16)
LIME = (205, 255, 11)


def cut_out(logo: Image.Image) -> Image.Image:
    """The mark lifted off its black ground, for showing on white: what is
    cream in the logo is ink here. How bright a pixel is says how much of the
    mark covers it."""
    r, g, b = logo.convert("RGB").split()
    light = ImageChops.lighter(ImageChops.lighter(r, g), b)
    cover = light.point(lambda v: 0 if v < 10 else min(255, round(v * 255 / 245)))
    # lime is the one colour with next to no blue in it. Look a little around
    # each pixel, so the soft edges go with the shape they belong to
    lack = ImageChops.subtract(g, b).filter(ImageFilter.MaxFilter(5))
    lime = lack.point(lambda v: 255 if v > 110 else 0)
    out = Image.composite(Image.new("RGB", logo.size, LIME), Image.new("RGB", logo.size, INK), lime)
    out.putalpha(cover)
    return out.crop(cover.getbbox())


def tile(mark: Image.Image, side: int, margin: float) -> Image.Image:
    """The icon: the mark on a white tile. `margin` is the share of the picture
    left empty on every side, which is where the shadow goes."""
    big = 2048
    edge = round(big * margin)
    box = [edge, edge, big - edge - 1, big - edge - 1]
    body = big - edge * 2
    radius = round(body * 0.2247)  # the corners Apple's own icons have
    shape = Image.new("L", (big, big), 0)
    ImageDraw.Draw(shape).rounded_rectangle(box, radius=radius, fill=255)

    out = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    if margin:
        shade = Image.new("L", (big, big), 0)
        shade.paste(shape.point(lambda v: v * 30 // 100), (0, round(big * 0.012)))
        out.putalpha(shade.filter(ImageFilter.GaussianBlur(big * 0.012)))
    # white at the top, a breath of grey at the foot
    ground = Image.linear_gradient("L").resize((big, big)).point(lambda v: 255 - v * 12 // 255)
    out.paste(Image.merge("RGB", [ground] * 3).convert("RGBA"), (0, 0), shape)
    # a thin edge, or the tile is lost on a white desktop
    rim = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    ImageDraw.Draw(rim).rounded_rectangle(box, radius=radius, outline=(0, 0, 0, 34), width=max(2, big // 340))
    out.alpha_composite(rim)

    tall = round(body * 0.6)
    small = mark.resize((round(mark.width * tall / mark.height), tall), Image.LANCZOS)
    out.alpha_composite(small, ((big - small.width) // 2, (big - tall) // 2))
    return out.resize((side, side), Image.LANCZOS)


def main() -> None:
    mark = cut_out(Image.open(SRC))
    height = 256
    mark.resize((round(mark.width * height / mark.height), height), Image.LANCZOS).save(os.path.join(ROOT, "mark.png"), optimize=True)

    # ---- raw rgba for the window icon, and the Windows .ico: no margin ----
    for side in (16, 32, 64):
        with open(os.path.join(ROOT, f"icon{side}.rgba"), "wb") as f:
            f.write(tile(mark, side, 0.0).tobytes())
    ico_sizes = [(n, n) for n in (16, 24, 32, 48, 64, 128, 256)]
    tile(mark, 256, 0.0).save(os.path.join(ROOT, "icon.ico"), format="ICO", sizes=ico_sizes)

    os.makedirs(os.path.join(ROOT, "linux"), exist_ok=True)
    for side in (48, 64, 128, 256, 512):
        tile(mark, side, 0.03).save(os.path.join(ROOT, "linux", f"{side}.png"), optimize=True)

    # ---- macOS .icns: on Apple's grid, 824 of 1024 with a shadow ----
    setdir = os.path.join(ROOT, "icon.iconset")
    os.makedirs(setdir, exist_ok=True)
    whole = tile(mark, 1024, 100 / 1024)
    for size in (16, 32, 128, 256, 512):
        for scale, ending in ((1, ""), (2, "@2x")):
            side = size * scale
            whole.resize((side, side), Image.LANCZOS).save(os.path.join(setdir, f"icon_{size}x{size}{ending}.png"))
    try:
        subprocess.run(["iconutil", "-c", "icns", setdir, "-o", os.path.join(ROOT, "icon.icns")], check=True)
        print("icon.icns written")
    except (subprocess.CalledProcessError, FileNotFoundError):
        print("iconutil missing — icon.icns skipped (the .iconset is still there)", file=sys.stderr)

    print("icons written to", ROOT)


if __name__ == "__main__":
    main()
