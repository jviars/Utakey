#!/usr/bin/env python3
"""Regenerate every icon the app needs from assets/branding/logo.png.

The logo is cream and lime on black. There are two icons of it, each a tile
with round corners: the mark in ink and lime on white, for a computer whose
windows are light, and as it is in the logo for one whose windows are dark.

Writes, next to the logo:
  icon16.rgba / icon32.rgba / icon64.rgba: raw RGBA for the window icon, and
  dark16.rgba / dark32.rgba / dark64.rgba for where windows are dark
  icon.ico: Windows icon in several sizes
  linux/*.png: the same for a Linux desktop
  icon.icns / dark.icns: macOS bundle icons (need iconutil)
  icon.iconset / dark.iconset: on the way to them, kept for inspection
  mac/AppIcon.icon: both in one, in layers, as macOS 26 and later want it
  mac/Assets.car: the same made ready for a bundle (needs Xcode 26 or later)
  mark.png: the mark with nothing behind it, for drawing inside the app

Run:  python3 packaging/make_icons.py   (needs Pillow)
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "branding")
SRC = os.path.join(ROOT, "logo.png")


INK = (15, 15, 16)
CREAM = (255, 238, 215)
LIME = (205, 255, 11)
# top and foot of the tile
WHITE = (255, 243)
BLACK = (30, 14)


def parts(logo: Image.Image) -> tuple[Image.Image, Image.Image]:
    """What the mark covers, and which part of that is lime. How bright a pixel
    is in the logo says how much of the mark covers it."""
    r, g, b = logo.convert("RGB").split()
    light = ImageChops.lighter(ImageChops.lighter(r, g), b)
    cover = light.point(lambda v: 0 if v < 10 else min(255, round(v * 255 / 245)))
    # lime is the one colour with next to no blue in it. Look a little around
    # each pixel, so the soft edges go with the shape they belong to
    lack = ImageChops.subtract(g, b).filter(ImageFilter.MaxFilter(5))
    lime = lack.point(lambda v: 255 if v > 110 else 0)
    around = cover.getbbox()
    return cover.crop(around), lime.crop(around)


def cut_out(logo: Image.Image, keys: tuple[int, int, int]) -> Image.Image:
    """The mark lifted off its black ground, with what is cream in the logo in
    the colour `keys`"""
    cover, lime = parts(logo)
    out = Image.composite(Image.new("RGB", cover.size, LIME), Image.new("RGB", cover.size, keys), lime)
    out.putalpha(cover)
    return out


def tile(mark: Image.Image, side: int, margin: float, ground: tuple[int, int] = WHITE) -> Image.Image:
    """The icon: the mark on a tile. `margin` is the share of the picture left
    empty on every side, which is where the shadow goes."""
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
    top, foot = ground
    paint = Image.linear_gradient("L").resize((big, big)).point(lambda v: top - v * (top - foot) // 255)
    out.paste(Image.merge("RGB", [paint] * 3).convert("RGBA"), (0, 0), shape)
    # a thin edge, or the tile is lost on a desktop of its own colour
    rim = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    edging = (0, 0, 0, 34) if top > 127 else (255, 255, 255, 38)
    ImageDraw.Draw(rim).rounded_rectangle(box, radius=radius, outline=edging, width=max(2, big // 340))
    out.alpha_composite(rim)

    tall = round(body * 0.6)
    small = mark.resize((round(mark.width * tall / mark.height), tall), Image.LANCZOS)
    out.alpha_composite(small, ((big - small.width) // 2, (big - tall) // 2))
    return out.resize((side, side), Image.LANCZOS)


def bundle_icon(whole: Image.Image, name: str) -> None:
    """a Mac .icns out of one large picture"""
    setdir = os.path.join(ROOT, f"{name}.iconset")
    os.makedirs(setdir, exist_ok=True)
    for size in (16, 32, 128, 256, 512):
        for scale, ending in ((1, ""), (2, "@2x")):
            side = size * scale
            whole.resize((side, side), Image.LANCZOS).save(os.path.join(setdir, f"icon_{size}x{size}{ending}.png"))
    try:
        subprocess.run(["iconutil", "-c", "icns", setdir, "-o", os.path.join(ROOT, f"{name}.icns")], check=True)
        print(f"{name}.icns written")
    except (subprocess.CalledProcessError, FileNotFoundError):
        print(f"iconutil missing: {name}.icns skipped (the .iconset is still there)", file=sys.stderr)


def layered_icon(logo: Image.Image) -> None:
    """Both icons in one file, for macOS 26 and later: the system puts the tile
    behind it itself, and chooses by how it is set up"""
    folder = os.path.join(ROOT, "mac")
    icon = os.path.join(folder, "AppIcon.icon")
    shutil.rmtree(icon, ignore_errors=True)
    os.makedirs(os.path.join(icon, "Assets"))

    cover, lime = parts(logo)
    side, tall = 1024, 614
    size = (round(cover.width * tall / cover.height), tall)
    at = ((side - size[0]) // 2, (side - size[1]) // 2)
    for name, part in (("lime", ImageChops.multiply(cover, lime)), ("keys", ImageChops.multiply(cover, ImageChops.invert(lime)))):
        layer = Image.new("L", (side, side), 0)
        layer.paste(part.resize(size, Image.LANCZOS), at)
        out = Image.new("RGBA", (side, side), LIME if name == "lime" else (255, 255, 255))
        out.putalpha(layer)
        out.save(os.path.join(icon, "Assets", f"{name}.png"), optimize=True)

    def colour(*rgb: int) -> str:
        return "srgb:" + ",".join(f"{v / 255:.5f}" for v in rgb) + ",1.00000"

    def solid(rgb: tuple[int, int, int]) -> dict:
        return {"solid": colour(*rgb)}

    def by_look(light: object, dark: object) -> list:
        # tinted, it is only told apart by how light it is
        return [{"value": light}] + [{"appearance": look, "value": dark} for look in ("dark", "tinted")]

    def ground(tones: tuple[int, int]) -> dict:
        return {"linear-gradient": [colour(*[tone] * 3) for tone in tones]}

    about = {
        "fill-specializations": by_look(ground(WHITE), ground(BLACK)),
        "groups": [{
            "layers": [
                {"glass": False, "image-name": "lime.png", "name": "lime", "fill": solid(LIME)},
                {"glass": False, "image-name": "keys.png", "name": "keys", "fill-specializations": by_look(solid(INK), solid(CREAM))},
            ],
            "specular": False,
            "shadow": {"kind": "none", "opacity": 0},
            "translucency": {"enabled": False, "value": 0.5},
        }],
        "supported-platforms": {"squares": ["macOS"]},
    }
    with open(os.path.join(icon, "icon.json"), "w") as f:
        json.dump(about, f, indent=2)
        f.write("\n")

    with tempfile.TemporaryDirectory() as made:
        try:
            subprocess.run(
                ["xcrun", "actool", icon, "--compile", made, "--app-icon", "AppIcon", "--platform", "macosx", "--minimum-deployment-target", "11.0",
                 "--output-partial-info-plist", os.path.join(made, "partial.plist"), "--output-format", "human-readable-text", "--warnings", "--errors"],
                check=True,
            )
            shutil.copy(os.path.join(made, "Assets.car"), os.path.join(folder, "Assets.car"))
            print("mac/Assets.car written")
        except (subprocess.CalledProcessError, FileNotFoundError):
            print("Xcode 26 or later is missing: mac/Assets.car skipped", file=sys.stderr)


def main() -> None:
    logo = Image.open(SRC)
    mark, light = cut_out(logo, INK), cut_out(logo, CREAM)
    height = 256
    mark.resize((round(mark.width * height / mark.height), height), Image.LANCZOS).save(os.path.join(ROOT, "mark.png"), optimize=True)

    # ---- raw rgba for the window icon, and the Windows .ico: no margin ----
    for side in (16, 32, 64):
        with open(os.path.join(ROOT, f"icon{side}.rgba"), "wb") as f:
            f.write(tile(mark, side, 0.0).tobytes())
        with open(os.path.join(ROOT, f"dark{side}.rgba"), "wb") as f:
            f.write(tile(light, side, 0.0, BLACK).tobytes())
    ico_sizes = [(n, n) for n in (16, 24, 32, 48, 64, 128, 256)]
    tile(mark, 256, 0.0).save(os.path.join(ROOT, "icon.ico"), format="ICO", sizes=ico_sizes)

    os.makedirs(os.path.join(ROOT, "linux"), exist_ok=True)
    for side in (48, 64, 128, 256, 512):
        tile(mark, side, 0.03).save(os.path.join(ROOT, "linux", f"{side}.png"), optimize=True)

    # ---- macOS .icns: on Apple's grid, 824 of 1024 with a shadow ----
    bundle_icon(tile(mark, 1024, 100 / 1024), "icon")
    bundle_icon(tile(light, 1024, 100 / 1024, BLACK), "dark")
    layered_icon(logo)

    print("icons written to", ROOT)


if __name__ == "__main__":
    main()
