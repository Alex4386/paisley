#!/usr/bin/env python3
"""Renders Icon/motif.svg into Paisley/Assets.xcassets/AppIcon.appiconset: the iOS icon full bleed (1024 px, the
system rounds it), and the Mac icons as the motif on a rounded square with the Mac's margin, at every size. sips
draws SVG on macOS. Run it after changing the motif; its output is committed.

    python3 apps/apple/Paisley/Scripts/make-icons.py
"""
import json
import os
import re
import subprocess
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MOTIF = os.path.join(ROOT, "Icon", "motif.svg")
OUT = os.path.join(ROOT, "Paisley", "Assets.xcassets", "AppIcon.appiconset")

CANVAS = 1024
# Apple's Mac icon grid: an 824 px rounded square centred on the 1024 px canvas, corner radius about 185 px.
MAC_SIZE = 824
MAC_RADIUS = 185
MAC_SIZES = [16, 32, 128, 256, 512]


def render(svg_path, png_path, px):
    subprocess.run(["sips", "-s", "format", "png", "-z", str(px), str(px), svg_path, "--out", png_path],
                   check=True, stdout=subprocess.DEVNULL)


def mac_svg(motif):
    """The motif scaled into the Mac's rounded square, with a soft shadow under it."""
    # sips ignores clip paths: the square is drawn as its own shape, and the motif (without its full-bleed
    # background) is scaled onto it.
    defs = re.search(r"<defs>(.*?)</defs>", motif, re.S).group(1)
    body = re.search(r"</defs>(.*)</svg>", motif, re.S).group(1)
    background = re.search(r"<rect [^>]*/>", body).group(0)
    fill = re.search(r'fill="([^"]+)"', background).group(1)
    body = body.replace(background, "", 1)
    inset = (CANVAS - MAC_SIZE) / 2
    scale = MAC_SIZE / CANVAS
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{CANVAS}" height="{CANVAS}" viewBox="0 0 {CANVAS} {CANVAS}">
  <defs>{defs}</defs>
  <rect x="{inset}" y="{inset + 12}" width="{MAC_SIZE}" height="{MAC_SIZE}" rx="{MAC_RADIUS}" fill="#000" opacity="0.28"/>
  <rect x="{inset}" y="{inset}" width="{MAC_SIZE}" height="{MAC_SIZE}" rx="{MAC_RADIUS}" fill="{fill}"/>
  <g transform="translate({inset} {inset}) scale({scale})">{body}</g>
</svg>
"""


def main():
    os.makedirs(OUT, exist_ok=True)
    for name in os.listdir(OUT):
        os.remove(os.path.join(OUT, name))
    with open(MOTIF) as f:
        motif = f.read()
    images = []
    render(MOTIF, os.path.join(OUT, "ios-1024.png"), 1024)
    images.append({"idiom": "universal", "platform": "ios", "size": "1024x1024", "filename": "ios-1024.png"})
    with tempfile.TemporaryDirectory() as tmp:
        mac = os.path.join(tmp, "mac.svg")
        with open(mac, "w") as f:
            f.write(mac_svg(motif))
        for size in MAC_SIZES:
            for scale in (1, 2):
                name = f"mac-{size}@{scale}x.png"
                render(mac, os.path.join(OUT, name), size * scale)
                images.append({"idiom": "mac", "size": f"{size}x{size}", "scale": f"{scale}x", "filename": name})
    with open(os.path.join(OUT, "Contents.json"), "w") as f:
        json.dump({"images": images, "info": {"author": "xcode", "version": 1}}, f, indent=2)
        f.write("\n")
    catalog = os.path.dirname(OUT)
    with open(os.path.join(catalog, "Contents.json"), "w") as f:
        json.dump({"info": {"author": "xcode", "version": 1}}, f, indent=2)
        f.write("\n")


if __name__ == "__main__":
    main()
